//! Lower the checked, pure Ebi functions reachable from a texture entry point.
use super::*;
use crate::textures::{
    CONTEXT_FIELDS, ShaderTarget, ShaderType, input_layout, mesh_context, shader_function,
    shader_type,
};
use ebi_core::math::{
    mesh_shader::{Input, MAX_WORDS, Stage, VARYING_COMPONENTS, VERTEX_ADDRESS},
    texture::shader,
};
use std::fmt::Write as _;

type Locals = BTreeMap<String, (ShaderType, String)>;

struct Scope<'a> {
    module: &'a str,
    captures: Env,
    work: u64,
    text_ops: u64,
    uniform_flow: bool,
}
impl Scope<'_> {
    fn error(&self, message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic::new("S170", message, self.module, span)
    }
    fn fail<T>(&self, message: impl Into<String>, span: Span) -> Result<T, Diagnostic> {
        Err(self.error(message, span))
    }
}

struct IndexCode {
    item: ShaderType,
    array_type: String,
    value: String,
    count: String,
    read: String,
    index: String,
    key: String,
}

struct FunctionCode {
    name: String,
    result: ShaderType,
    work: u64,
    text_ops: u64,
}

struct Compiler<'a, 'b, 'c> {
    runtime: &'a mut Runtime<'b, 'c>,
    source: String,
    functions: BTreeMap<String, Option<FunctionCode>>,
    next_local: usize,
    uses_power: bool,
    mesh: bool,
    fragment: bool,
    structs: BTreeMap<String, String>,
    strings: Vec<u8>,
    helpers: BTreeMap<String, String>,
}

pub(super) struct ShaderProgram {
    pub source: Value,
    pub settings: Vec<(&'static str, Value)>,
    pub bound: Values,
}

impl ShaderProgram {
    pub(super) fn into_entries(self) -> (impl Iterator<Item = (&'static str, Value)>, Values) {
        (
            std::iter::once(("wgsl", self.source)).chain(self.settings),
            self.bound,
        )
    }
}

impl Runtime<'_, '_> {
    pub(super) fn shader_arguments(
        &mut self,
        program: ShaderProgram,
        span: Span,
    ) -> Result<Values, Diagnostic> {
        let (entries, bound) = program.into_entries();
        let mut args: Values = entries.map(|(n, v)| (n.to_owned(), v)).collect();
        self.observe_bound_signals(&bound);
        let mut inputs = Values::new();
        for (name, value) in bound {
            inputs.insert(name, self.sample_signal(value, span)?);
        }
        args.insert("inputs".into(), Value::Record(inputs));
        Ok(args)
    }

    pub(super) fn shader_program(
        &mut self,
        shader_value: &Value,
        span: Span,
        target: ShaderTarget,
    ) -> Result<ShaderProgram, Diagnostic> {
        let Value::Function { key, .. } = shader_value else {
            return self.fail("S170", "expected a declared shader function", span);
        };
        let Some((group, callable)) = self
            .function_group(key)
            .filter(|group| group.clauses.len() == 1)
            .and_then(|group| {
                self.callable_signature(group)
                    .filter(|sig| target.accepts(sig))
                    .map(|sig| (group.clone(), sig))
            })
        else {
            return self.fail(
                "S170",
                format!(
                    "expected a checked shader from {} to {}",
                    target.context(),
                    target.result()
                ),
                span,
            );
        };
        let varying = target.varying(&callable);
        let signature = crate::analysis::remaining_signature(
            self.function_signature(&group.clauses[0])
                .expect("checked shader"),
            &group.types,
            |_| false,
        );
        let dpi = Value::scalar(self.animation.dpi);
        let mut compiler = Compiler {
            runtime: self,
            source: String::new(),
            functions: BTreeMap::new(),
            next_local: 0,
            uses_power: false,
            mesh: matches!(target, ShaderTarget::Mesh(_)),
            fragment: target == ShaderTarget::Mesh(Stage::Fragment),
            structs: BTreeMap::new(),
            strings: Vec::new(),
            helpers: BTreeMap::new(),
        };
        let module = compiler.runtime.module.clone();
        let entry = compiler.function(key, &module, span)?;
        let (entry_name, entry_work, text_ops) = (entry.name.clone(), entry.work, entry.text_ops);
        let mut unbound = ["ctx", "ebi_varying"].into_iter();
        let mut arguments = signature
            .parameters
            .iter()
            .map(|parameter| {
                if group.bound.contains_key(&parameter.name) {
                    String::new()
                } else {
                    unbound.next().expect("checked shader parameter").to_owned()
                }
            })
            .collect::<Vec<_>>();
        let inputs = signature
            .parameters
            .iter()
            .enumerate()
            .filter(|(_, parameter)| group.bound.contains_key(&parameter.name))
            .map(|(position, parameter)| (parameter.name.as_str(), (position, &parameter.ty)))
            .collect::<BTreeMap<_, _>>();
        if let ShaderTarget::Mesh(stage) = target {
            let mut offset = 1;
            let mut layout = Vec::new();
            for (name, (position, ty)) in inputs {
                let input = input_layout(ty).ok_or_else(|| {
                    compiler
                        .runtime
                        .error("S170", format!("{ty} has no shader input layout"), span)
                })?;
                let width = input
                    .width()
                    .map_err(|message| compiler.runtime.error("S170", message, span))?;
                arguments[position] = load_input(&input, &format!("{offset}u"));
                offset += width;
                if offset > MAX_WORDS {
                    return Err(compiler.runtime.error(
                        "S170",
                        "mesh shader arguments exceed the buffer limit",
                        span,
                    ));
                }
                layout.push((name, input));
            }
            let binding = match stage {
                Stage::Vertex | Stage::GenerateVertices => 0,
                Stage::Fragment | Stage::GenerateTriangles => 1,
            };
            let mut source = String::new();
            compiler.write_mesh_helpers(&mut source, stage);
            let call = format!("{entry_name}({})", arguments.join(", "));
            let context = shader_type(&mesh_context(stage))
                .expect("mesh context")
                .wgsl();
            if let Some(input) = &varying
                && input
                    .width()
                    .map_or(true, |size| size > 2 * VARYING_COMPONENTS)
            {
                return Err(compiler.runtime.error(
                    "S170",
                    "mesh shader varying exceeds the stage interface",
                    span,
                ));
            }
            let mut stage_io = StageIo::default();
            match stage {
                Stage::Vertex => {
                    if let Some(input) = &varying {
                        stage_io.walk(input, Some("result.f1"), true);
                    }
                    let lanes = stage_io.vertex_values();
                    let point = if varying.is_some() {
                        "result.f0"
                    } else {
                        "result"
                    };
                    writeln!(source, "fn ika_mesh_vertex(position: vec3f, normal: vec3f) -> IkaMeshOutput {{
    let ctx = {context}(array<f32, 3>(normal.x, normal.y, normal.z), array<f32, 3>(position.x, position.y, position.z));
    let result = {call};
    let p = {point};
    return IkaMeshOutput(vec3f(p[0], p[1], p[2]), {lanes});
}}").unwrap();
                }
                Stage::Fragment => {
                    let varying = varying.as_ref().map_or(String::new(), |input| {
                        format!("let ebi_varying = {};", stage_io.walk(input, None, true))
                    });
                    writeln!(source, "fn ika_mesh_fragment(position: vec3f, normal: vec3f, front: bool, base: vec4f,
    smooth0: vec4f, smooth1: vec4f, flat0: vec4u, flat1: vec4u, lit: bool) -> vec4f {{
    let ctx = {context}(front, array<f32, 3>(normal.x, normal.y, normal.z), ika_mesh_footprint(position), array<f32, 3>(position.x, position.y, position.z));
    {varying}
    return {call};
}}").unwrap();
                }
                Stage::GenerateVertices | Stage::GenerateTriangles => {
                    writeln!(source, "{GENERATOR_BINDINGS}").unwrap();
                    let result = if stage == Stage::GenerateVertices {
                        GENERATE_VERTEX
                    } else {
                        GENERATE_TRIANGLE
                    };
                    writeln!(
                        source,
                        "@compute @workgroup_size(64)
fn generate(@builtin(global_invocation_id) id: vec3u) {{
    if (id.x >= mesh_counts.x) {{ return; }}
    let ctx = {context}(f32(id.x), f32(mesh_counts.z), f32(mesh_counts.y));
    let result = {call};
    {result}
}}"
                    )
                    .unwrap();
                }
            }
            if stage_io.smooth.len() > VARYING_COMPONENTS
                || stage_io.flat.len() > VARYING_COMPONENTS
            {
                return Err(compiler.runtime.error("S170", format!(
                    "mesh shader varyings allow {VARYING_COMPONENTS} interpolated and {VARYING_COMPONENTS} flat components"
                ), span));
            }
            return Ok(ShaderProgram {
                source: Value::String(
                    source
                        .replace("ebi_", &format!("ebi{binding}_"))
                        .replace("Ebi", &format!("Ebi{binding}_"))
                        .into(),
                ),
                settings: vec![
                    ("layout", json_setting(&layout)),
                    ("work", Value::scalar(entry_work.max(1))),
                    ("text_ops", Value::scalar(text_ops)),
                    (
                        "literals",
                        Value::String(
                            String::from_utf8(compiler.strings)
                                .expect("collected UTF-8 literals")
                                .into(),
                        ),
                    ),
                    ("varying", json_setting(&varying)),
                ],
                bound: group.bound.clone(),
            });
        }
        let mut offset = 1;
        let mut loads = String::new();
        let material = target == ShaderTarget::Material;
        let input_limit = if material {
            ebi_core::material::SHADER_INPUT_COMPONENTS
        } else {
            shader::MAX_INPUT_COMPONENTS
        };
        let webgl = cfg!(all(target_arch = "wasm32", feature = "webgl"));
        let read = |index: usize| {
            if material {
                format!("param({}u)[{}u]", index / 4, index % 4)
            } else if webgl {
                format!("ika_input({index}u)")
            } else {
                format!("ebi_inputs[{index}u]")
            }
        };
        // Records are packed in sorted name order. Invoke the callback in its declared order.
        for (name, (position, ty)) in inputs {
            let ty = shader_type(ty).expect("checked shader input");
            let components = match ty {
                ShaderType::Number | ShaderType::Bool => 1,
                ShaderType::Color => 4,
                ShaderType::List(count) => count,
                _ => {
                    return Err(compiler.runtime.error(
                        "S170",
                        "only the GPU supplies ShaderContext",
                        span,
                    ));
                }
            };
            if offset + components > input_limit {
                return Err(compiler.runtime.error(
                    "S170",
                    "shader inputs exceed the GPU input component limit",
                    span,
                ));
            }
            let expression = match ty {
                ShaderType::Number => read(offset),
                ShaderType::Bool => format!("{} != 0.0f", read(offset)),
                ShaderType::Color | ShaderType::List(_) => {
                    wgsl_call(&ty.wgsl(), (offset..offset + components).map(read))
                }
                _ => unreachable!("checked shader input"),
            };
            writeln!(loads, "    // {name}: {components} f32 component(s) at offset {offset}\n    let input_{offset} = {expression};").unwrap();
            arguments[position] = format!("input_{offset}");
            offset += components;
        }

        let mut source = String::new();
        if !material && !webgl {
            source.push_str(
                "@group(0) @binding(0) var ebi_output: texture_storage_2d<rgba8unorm, write>;
             @group(0) @binding(1) var<storage, read> ebi_inputs: array<f32>;

",
            );
        }
        source.push_str("struct EbiShaderContext {\n");
        for (field, ty, _) in CONTEXT_FIELDS {
            writeln!(source, "    {field}: {},", ty.wgsl()).unwrap();
        }
        source.push_str(
            "}

",
        );
        compiler.write_functions(&mut source);
        if material {
            source.push_str(
                "fn material(input: SurfaceInput) -> vec4f {
    let uv = input.uv;
    let size = max(input.bounds.zw - input.bounds.xy, vec2f(1.0e-6f));
",
            );
        } else if webgl {
            source.push_str("fn ika_pixel(uv: vec2f, size: vec2u) -> vec4f {\n");
        } else {
            let workgroup = shader::WORKGROUP;
            writeln!(
                source,
                "@compute @workgroup_size({workgroup}, {workgroup})
fn main(@builtin(global_invocation_id) id: vec3u) {{
    let size = textureDimensions(ebi_output);
    if (any(id.xy >= size)) {{ return; }}
    let uv = (vec2f(id.xy) + vec2f(0.5f)) / vec2f(size);",
            )
            .unwrap();
        }
        writeln!(source, "    let dpi = {};", read(0)).unwrap();
        writeln!(
            source,
            "    let ctx = EbiShaderContext({});",
            CONTEXT_FIELDS
                .map(|(_, _, expression)| expression)
                .join(", ")
        )
        .unwrap();
        source.push_str(&loads);
        let arguments = arguments.join(", ");
        if material || webgl {
            writeln!(source, "    return {entry_name}({arguments});\n}}").unwrap();
        } else {
            writeln!(
                source,
                "    textureStore(ebi_output, id.xy, {entry_name}({arguments}));\n}}",
            )
            .unwrap();
        }
        let work = entry_work.saturating_add(offset as u64);
        Ok(ShaderProgram {
            source: Value::String(source.into()),
            settings: vec![("work", Value::scalar(work)), ("dpi", dpi)],
            bound: group.bound.clone(),
        })
    }
}

impl ShaderType {
    fn wgsl(&self) -> String {
        match self {
            Self::Number => "f32".into(),
            Self::Bool => "bool".into(),
            Self::Color => "vec4f".into(),
            Self::Texture | Self::SceneTexture => "u32".into(),
            Self::List(count) => format!("array<f32, {count}>"),
            Self::Context => "EbiShaderContext".into(),
            Self::Record(fields) => {
                let signature = format!("{fields:?}");
                format!("EbiRecord_{}", ebi_core::digest(signature.as_bytes()))
            }
            Self::Sequence(item, count) => format!("array<{}, {count}>", item.wgsl()),
            Self::String => "vec3u".into(),
            Self::Optional(item) => Self::Record(option_fields(item)).wgsl(),
            Self::Array(_) => "vec4u".into(),
        }
    }
}

impl Compiler<'_, '_, '_> {
    fn function(
        &mut self,
        key: &str,
        source: &str,
        span: Span,
    ) -> Result<&FunctionCode, Diagnostic> {
        if !self.functions.contains_key(key) {
            let error = |message| Diagnostic::new("S170", message, source, span);
            if self
                .functions
                .values()
                .filter(|value| value.is_none())
                .count()
                >= self.runtime.limits.max_call_depth.min(32)
            {
                return Err(error("shader helper nesting limit exceeded"));
            }
            let group = self
                .runtime
                .function_group(key)
                .cloned()
                .filter(|group| group.clauses.len() == 1)
                .ok_or_else(|| error("shader calls require a declared function with one clause"))?;
            let function = &group.clauses[0];
            let signature = self
                .runtime
                .function_signature(function)
                .map(|signature| crate::analysis::remaining_signature(signature, &group.types, |_| false))
                .filter(shader_function)
                .ok_or_else(|| error("shader functions require concrete GPU-compatible types and at most the sig capability"))?;
            let result = shader_type(&signature.result).expect("checked shader result");
            self.declare(&result, source, span)?;
            let mut locals = Locals::new();
            let mut parameters = Vec::new();
            for (index, parameter) in signature.parameters.iter().enumerate() {
                let ty = shader_type(&parameter.ty).expect("checked shader parameter");
                self.declare(&ty, source, span)?;
                let local = format!("arg_{index}");
                parameters.push(format!("{local}: {}", ty.wgsl()));
                locals.insert(parameter.name.clone(), (ty, local));
            }

            let name = format!("ebi_fn_{}", self.functions.len());
            self.functions.insert(key.to_owned(), None);
            self.runtime.record_function(key, &group);
            let mut scope = Scope {
                module: &function.module,
                captures: self.runtime.function_scope(&group, &function.module),
                work: 0,
                text_ops: 0,
                uniform_flow: self.fragment && self.functions.len() == 1,
            };
            let mut body = String::new();
            self.block(&function.body, &mut scope, locals, &mut body, 1)?;
            writeln!(
                self.source,
                "fn {name}({}) -> {} {{\n{body}}}\n",
                parameters.join(", "),
                result.wgsl()
            )
            .unwrap();
            self.functions.insert(
                key.to_owned(),
                Some(FunctionCode {
                    name,
                    result,
                    work: scope.work,
                    text_ops: scope.text_ops,
                }),
            );
        }
        self.functions[key]
            .as_ref()
            .ok_or_else(|| Diagnostic::new("S170", "shader recursion is unsupported", source, span))
    }

    fn block(
        &mut self,
        statements: &[Statement],
        scope: &mut Scope<'_>,
        mut locals: Locals,
        out: &mut String,
        depth: usize,
    ) -> Result<(), Diagnostic> {
        let indent = "    ".repeat(depth);
        for statement in statements {
            scope.work = scope.work.saturating_add(1);
            self.runtime.work(statement.span)?;
            match &statement.kind {
                StatementKind::Bind {
                    kind: BindingKind::Let,
                    name,
                    value,
                    ..
                } => {
                    let (ty, value) = self.expression(value, scope, &locals)?;
                    let local = format!("local_{}", self.next_local);
                    self.next_local += 1;
                    writeln!(out, "{indent}let {local} = {value};").unwrap();
                    locals.insert(name.clone(), (ty, local));
                }
                StatementKind::Return(Some(value)) => {
                    let (_, value) = self.expression(value, scope, &locals)?;
                    writeln!(out, "{indent}return {value};").unwrap();
                }
                StatementKind::If { condition, yes, no } => {
                    let (_, condition) = self.expression(condition, scope, &locals)?;
                    let prev_uniform = scope.uniform_flow;
                    let returns = block_returns(yes) || block_returns(no);
                    scope.uniform_flow = false;
                    writeln!(out, "{indent}if ({condition}) {{").unwrap();
                    self.block(yes, scope, locals.clone(), out, depth + 1)?;
                    if !no.is_empty() {
                        writeln!(out, "{indent}}} else {{").unwrap();
                        self.block(no, scope, locals.clone(), out, depth + 1)?;
                    }
                    writeln!(out, "{indent}}}").unwrap();
                    if !returns {
                        scope.uniform_flow = prev_uniform;
                    }
                }
                _ => {
                    return scope.fail(
                        "shaders support let bindings, if statements, and return",
                        statement.span,
                    );
                }
            }
        }
        Ok(())
    }

    fn capture(&mut self, expr: &Expr, scope: &Scope<'_>) -> Result<Value, Diagnostic> {
        if let ExprKind::Name(name) = &expr.kind
            && let Some(declaration) = prelude::values().get(name.as_str())
        {
            return Ok(declaration.value.clone());
        }
        let binding = self.runtime.resolve_binding(expr, &scope.captures).cloned();
        let Some(binding @ (Binding::Value(_) | Binding::Deferred(_))) = binding else {
            return scope.fail(
                "expected a static shader capture; bind changing values as sig parameters",
                expr.span,
            );
        };
        if matches!(binding, Binding::Value(Value::Signal(_))) {
            return scope.fail("bind signals as shader parameters", expr.span);
        }
        let previous = std::mem::replace(&mut self.runtime.module, scope.module.to_owned());
        let value = self.runtime.binding_value(&binding, expr.span);
        self.runtime.module = previous;
        value
    }

    fn expression(
        &mut self,
        expr: &Expr,
        scope: &mut Scope<'_>,
        locals: &Locals,
    ) -> Result<(ShaderType, String), Diagnostic> {
        // Fixed indexing, like field access, is folded into the instruction that uses it.
        let executes = match &expr.kind {
            ExprKind::Unary(..)
            | ExprKind::Binary(..)
            | ExprKind::Conditional { .. }
            | ExprKind::Call { .. } => true,
            ExprKind::Index(_, index) => {
                crate::list_functions::constant_count(Some(index), None).is_none()
            }
            _ => false,
        };
        if executes {
            scope.work = scope.work.saturating_add(1);
        }
        self.runtime.work(expr.span)?;
        let error = |message| Diagnostic::new("S170", message, scope.module, expr.span);
        use ShaderType::*;
        match &expr.kind {
            ExprKind::Number(raw) => ebi_core::Number::parse(raw)
                .and_then(|number| self.literal(&Value::Number(number)))
                .map_err(|message| scope.error(message, expr.span)),
            ExprKind::String(value) if self.mesh => self
                .literal(&Value::String(value.as_str().into()))
                .map_err(|message| scope.error(message, expr.span)),
            ExprKind::List(items) => {
                let values = items
                    .iter()
                    .map(|item| self.expression(item, scope, locals))
                    .collect::<Result<Vec<_>, _>>()?;
                let Some((ty, _)) = values.first() else {
                    return Err(error("empty shader list needs a fixed representation"));
                };
                let ty = match ty {
                    Number => List(values.len()),
                    ty if self.mesh => Sequence(Box::new(ty.clone()), values.len()),
                    _ => return Err(error("this shader target requires numeric list elements")),
                };
                Ok((
                    ty.clone(),
                    wgsl_call(&ty.wgsl(), values.into_iter().map(|(_, v)| v)),
                ))
            }
            ExprKind::Record(fields) if self.mesh => {
                let ordered = fields
                    .iter()
                    .map(|(k, v)| Ok((k.clone(), self.expression(v, scope, locals)?)))
                    .collect::<Result<BTreeMap<_, _>, Diagnostic>>()?;
                let ty = Record(
                    ordered
                        .iter()
                        .map(|(name, (ty, _))| (name.clone(), ty.clone()))
                        .collect(),
                );
                self.declare(&ty, scope.module, expr.span)?;
                Ok((
                    ty.clone(),
                    wgsl_call(&ty.wgsl(), ordered.into_values().map(|(_, v)| v)),
                ))
            }
            ExprKind::Bool(value) => Ok((Bool, value.to_string())),
            ExprKind::Name(name) if locals.contains_key(name) => Ok(locals[name].clone()),
            ExprKind::Name(_) | ExprKind::Member(_, _) => {
                if let ExprKind::Member(base, field) = &expr.kind {
                    if let ExprKind::Name(name) = &base.kind
                        && let Some((Context, value)) = locals.get(name)
                        && let Some((field, ty, _)) = CONTEXT_FIELDS
                            .into_iter()
                            .find(|(name, _, _)| field == name)
                    {
                        return Ok((ty, format!("({value}).{field}")));
                    }
                    if let ExprKind::Call { callee, args, .. } = &base.kind
                        && let ExprKind::Member(color, method) = &callee.kind
                        && method == "to_rgb"
                        && args.is_empty()
                        && let Some(channel) = match field.as_str() {
                            "red" => Some('r'),
                            "green" => Some('g'),
                            "blue" => Some('b'),
                            "alpha" => Some('a'),
                            _ => None,
                        }
                    {
                        let (_, value) = self.expression(color, scope, locals)?;
                        return Ok((Number, format!("({value}).{channel}")));
                    }
                    if self.mesh {
                        let (ty, value) = self.expression(base, scope, locals)?;
                        return match ty {
                            Record(fields) => {
                                let (index, (_, field_type)) = fields
                                    .into_iter()
                                    .enumerate()
                                    .find(|(_, (name, _))| name == field)
                                    .ok_or_else(|| {
                                        scope.error(
                                            format!("shader record has no field {field}"),
                                            expr.span,
                                        )
                                    })?;
                                Ok((field_type, format!("({value}).f{index}")))
                            }
                            Array(_) if field == "shape" => Ok((
                                Array(Box::new(Input::Scalar(Unit::Number))),
                                format!("vec4u(({value}).z, ({value}).w, 0u, 0u)"),
                            )),
                            _ => Err(error("shader member access requires a record")),
                        };
                    }
                }
                let value = self.capture(expr, scope)?;
                self.literal(&value)
                    .map_err(|message| scope.error(message, expr.span))
            }
            ExprKind::Unary(op, value) => {
                let (ty, value) = self.expression(value, scope, locals)?;
                match (op.as_str(), ty) {
                    ("+", Number) => Ok((Number, value)),
                    ("-", Number) => Ok((Number, format!("(-({value}))"))),
                    ("not" | "!", Bool) => Ok((Bool, format!("(!{value})"))),
                    _ => Err(error("unsupported unary shader operator")),
                }
            }
            ExprKind::Binary(op, left, right) => {
                let (a, lhs) = self.expression(left, scope, locals)?;
                let prev_uniform = scope.uniform_flow;
                if matches!(op.as_str(), "and" | "or") {
                    scope.uniform_flow = false;
                }
                let (b, rhs) = self.expression(right, scope, locals)?;
                scope.uniform_flow = prev_uniform;
                match (op.as_str(), a, b) {
                    ("%", Number, Number) if self.mesh => {
                        Ok((Number, format!("ika_mesh_remainder({lhs}, {rhs})")))
                    }
                    ("+" | "-" | "*" | "/" | "%", Number, Number) => {
                        Ok((Number, format!("({lhs} {op} {rhs})")))
                    }
                    ("**", Number, Number) => {
                        self.uses_power = true;
                        Ok((Number, format!("ebi_pow({lhs}, {rhs})")))
                    }
                    ("==" | "!=" | "<" | "<=" | ">" | ">=", Number, Number)
                    | ("==" | "!=", Bool, Bool) => Ok((Bool, format!("({lhs} {op} {rhs})"))),
                    ("==" | "!=", Color, Color) => Ok((
                        Bool,
                        format!(
                            "{}({lhs} {op} {rhs})",
                            if op == "==" { "all" } else { "any" }
                        ),
                    )),
                    ("==" | "!=", String, String) if self.mesh => {
                        scope.text_ops = scope.text_ops.saturating_add(1);
                        let negate = if op == "!=" { "!" } else { "" };
                        Ok((Bool, format!("{negate}ebi_string_equal({lhs}, {rhs})")))
                    }
                    ("and", Bool, Bool) => Ok((Bool, format!("({lhs} && {rhs})"))),
                    ("or", Bool, Bool) => Ok((Bool, format!("({lhs} || {rhs})"))),
                    _ => Err(error("unsupported binary shader operator")),
                }
            }
            ExprKind::Index(value, index) => {
                let (ty, value) = self.expression(value, scope, locals)?;
                match ty {
                    Array(item) if self.mesh => {
                        self.array_index(&item, &value, index, scope, locals)
                    }
                    List(count) | Sequence(_, count) => {
                        let item = match &ty {
                            List(_) => Number,
                            Sequence(item, _) => (**item).clone(),
                            _ => unreachable!("fixed shader list"),
                        };
                        if let Some(index) =
                            crate::list_functions::constant_count(Some(index), None)
                            && index < count
                        {
                            Ok((item, format!("({value})[{index}u]")))
                        } else if self.mesh {
                            let index_code = self.expression(index, scope, locals)?.1;
                            let array_type = ty.wgsl();
                            self.optional_index(
                                IndexCode {
                                    item,
                                    array_type,
                                    value,
                                    count: format!("{count}.0f"),
                                    read: "buffer_value[u32(index)]".into(),
                                    index: index_code,
                                    key: format!("fixed_{}", ty.wgsl()),
                                },
                                scope.module,
                                index.span,
                            )
                        } else {
                            Err(error("shader list indices must be constant and in bounds"))
                        }
                    }
                    _ => Err(error("shader indexing requires a fixed-size list")),
                }
            }
            ExprKind::Call { callee, args, .. } => {
                let args = self.runtime.call_arguments(scope.module, expr, args);
                if let ExprKind::Member(receiver, method) = &callee.kind
                    && method == "sample"
                {
                    if !self.fragment {
                        return Err(error(
                            "Texture.sample and SceneTexture.sample require a mesh fragment function in shaders",
                        ));
                    }
                    let (ty, texture) = self.expression(receiver, scope, locals)?;
                    let premul = match ty {
                        Texture => "false",
                        SceneTexture => "true",
                        _ => {
                            return Err(error("sample requires a bound Texture or SceneTexture"));
                        }
                    };
                    let uv = crate::timing::argument(args, 0, "uv")
                        .ok_or_else(|| error("sample requires normalized coordinates"))?;
                    let (_, uv) = self.expression(uv, scope, locals)?;
                    let repeat_x = crate::timing::argument(args, 1, "repeat_x")
                        .map(|arg| self.expression(arg, scope, locals).map(|(_, value)| value))
                        .transpose()?
                        .unwrap_or_else(|| "false".into());
                    let repeat_y = crate::timing::argument(args, 2, "repeat_y")
                        .map(|arg| self.expression(arg, scope, locals).map(|(_, value)| value))
                        .transpose()?
                        .unwrap_or_else(|| "false".into());
                    scope.work = scope.work.saturating_add(4);
                    let to_vec = self.ensure_convert(2, false);
                    let to_arr = self.ensure_convert(4, true);
                    let wrap = format!("(select(0u, 1u, {repeat_x}) | select(0u, 2u, {repeat_y}))");
                    if scope.uniform_flow {
                        self.ensure_helper("ebi_sample_grad", || {
                            format!(
                                "fn ebi_sample_grad(tex: u32, uv: vec2f, wrap: u32, premul: bool) -> array<f32, 4> {{
    let dx = dpdx(uv);
    let dy = dpdy(uv);
    return {to_arr}(ika_mesh_sample(tex, uv, dx, dy, wrap, premul));
}}
"
                            )
                        });
                        return Ok((
                            List(4),
                            format!("ebi_sample_grad({texture}, {to_vec}({uv}), {wrap}, {premul})"),
                        ));
                    }
                    return Ok((
                        List(4),
                        format!(
                            "{to_arr}(ika_mesh_sample({texture}, {to_vec}({uv}), vec2f(0.0), vec2f(0.0), {wrap}, {premul}))"
                        ),
                    ));
                }
                if self.mesh {
                    let unwrap_args = match (&callee.kind, args) {
                        (ExprKind::Member(option, method), [(_, default)])
                            if method == "unwrap" =>
                        {
                            Some((option.as_ref(), default))
                        }
                        (ExprKind::Name(name), _) if name == "unwrap" => {
                            crate::timing::argument(args, 0, "option")
                                .zip(crate::timing::argument(args, 1, "default"))
                        }
                        _ => None,
                    };
                    if let Some((option, default)) = unwrap_args {
                        return self.unwrap(option, default, scope, locals, expr.span);
                    }
                }
                self.call(callee, args, scope, locals, expr.span)
            }
            _ => Err(error("this expression cannot be lowered to WGSL")),
        }
    }

    fn call(
        &mut self,
        callee: &Expr,
        args: &[(Option<String>, Expr)],
        scope: &mut Scope<'_>,
        locals: &Locals,
        span: Span,
    ) -> Result<(ShaderType, String), Diagnostic> {
        let error = |message| Diagnostic::new("S170", message, scope.module, span);
        let Some(builtin) = (match &callee.kind {
            ExprKind::Name(name) => prelude::builtin(name),
            _ => None,
        }) else {
            let Value::Function { key, .. } = self.capture(callee, scope)? else {
                return Err(error("expected a direct shader helper call"));
            };
            let group = self
                .runtime
                .function_group(&key)
                .cloned()
                .ok_or_else(|| error("expected a declared shader helper"))?;
            let mut index = 0;
            let mut values = Vec::with_capacity(group.clauses[0].parameters.len());
            for parameter in &group.clauses[0].parameters {
                let value = if let Some(value) = group.bound.get(&parameter.name) {
                    self.literal(value)
                        .map_err(|message| scope.error(message, span))?
                } else {
                    let argument = crate::timing::argument(args, index, &parameter.name)
                        .ok_or_else(|| {
                            error("shader helper calls must supply all remaining parameters")
                        })?;
                    index += 1;
                    self.expression(argument, scope, locals)?
                };
                values.push(value);
            }
            let function = self.function(&key, scope.module, span)?;
            scope.work = scope.work.saturating_add(function.work);
            scope.text_ops = scope.text_ops.saturating_add(function.text_ops);
            return Ok((
                function.result.clone(),
                wgsl_call(&function.name, values.into_iter().map(|(_, v)| v)),
            ));
        };
        let ordered = builtin
            .parameters
            .iter()
            .enumerate()
            .map(|(index, parameter)| crate::timing::argument(args, index, parameter.name))
            .collect::<Vec<_>>();
        if builtin.name == "Color" {
            let text = match ordered.as_slice() {
                [
                    Some(Expr {
                        kind: ExprKind::String(text),
                        ..
                    }),
                ] => text.as_str(),
                _ => return Err(error("shader Color requires a literal color string")),
            };
            return ebi_core::Color::parse(text)
                .and_then(|color| self.literal(&Value::Color(color)))
                .map_err(|message| scope.error(message, span));
        }
        let mut values = Vec::new();
        for argument in ordered.into_iter().flatten() {
            let (ty, mut value) = self.expression(argument, scope, locals)?;
            if self.mesh
                && values.is_empty()
                && matches!(builtin.name, "sin" | "cos" | "tan")
                && self
                    .runtime
                    .module_by_id(scope.module)
                    .and_then(|module| {
                        module
                            .checked
                            .result_types
                            .get(&(argument.span.start, argument.span.end))
                    })
                    .and_then(ebi_core::math::operations::scalar_unit)
                    == Some(Unit::Angle)
            {
                value = format!("radians({value})");
            }
            values.push((ty, value));
        }
        use ShaderType::*;
        if self.mesh
            && builtin.name == "len"
            && let [(ty, value)] = values.as_slice()
        {
            return match ty {
                String => Ok((Number, format!("f32(({value}).z)"))),
                Array(_) => Ok((Number, format!("f32(({value}).y)"))),
                List(count) | Sequence(_, count) => Ok((Number, format!("{count}.0f"))),
                _ => Err(error("len requires a shader String, Array, or List")),
            };
        }
        if matches!(
            builtin.name,
            "perlin_noise" | "simplex_noise" | "voronoi_noise" | "white_noise" | "gabor_noise"
        ) {
            let name = builtin.name;
            if !self.mesh {
                return Err(error(&format!(
                    "GPU {name} requires a mesh shader or generator"
                )));
            }
            let [(List(2), point)] = values.as_slice() else {
                return Err(error(&format!(
                    "{name} requires a two-dimensional Number vector"
                )));
            };
            scope.work = scope.work.saturating_add(match name {
                "voronoi_noise" => 25 * 24,
                "gabor_noise" => 25 * 32,
                "white_noise" => 20,
                _ => 48,
            });
            let to_vec = self.ensure_convert(2, false);
            let to_arr = self.ensure_convert(3, true);
            return Ok((List(3), format!("{to_arr}(ika_{name}({to_vec}({point})))")));
        }
        if matches!(builtin.name, "dot" | "norm" | "cross" | "normalize") {
            let Some((List(count @ 2..=4), _)) = values.first() else {
                return Err(error(
                    "shader vector math requires fixed-size lists of 2 to 4 numbers",
                ));
            };
            let count = *count;
            if values.iter().any(|(ty, _)| *ty != List(count)) {
                return Err(error("shader vector arguments must have the same length"));
            }
            if builtin.name == "cross" && count != 3 {
                return Err(error("cross requires Lists of length 3"));
            }
            let convert = self.ensure_convert(count, false);
            let args = join_csv(values.iter().map(|(_, v)| format!("{convert}({v})")));
            let function = match builtin.name {
                "norm" => return Ok((Number, format!("length({args})"))),
                "dot" => return Ok((Number, format!("dot({args})"))),
                "normalize" => {
                    let vector = format!("vec{count}f");
                    let name = format!("ebi_normalize{count}");
                    self.ensure_helper(&name, || {
                        format!(
                            "fn {name}(value: {vector}) -> {vector} {{\n    let magnitude = length(value);\n    if (magnitude == 0.0) {{ return {vector}(0.0); }}\n    return value / magnitude;\n}}\n"
                        )
                    });
                    name
                }
                _ => "cross".into(),
            };
            let convert_back = self.ensure_convert(count, true);
            return Ok((List(count), format!("{convert_back}({function}({args}))")));
        }
        if !values.iter().all(|(ty, _)| *ty == Number) {
            return Err(error(
                "this shader builtin requires unitless Number arguments",
            ));
        }
        let name = builtin.name;
        let call = match name {
            "Rgb" => {
                if values.len() == 3 {
                    values.push((Number, "1.0f".into()));
                }
                return Ok((Color, wgsl_call("vec4f", values.iter().map(|(_, v)| v))));
            }
            "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "atan2" | "abs" | "floor"
            | "ceil" | "trunc" | "sign" | "sqrt" | "exp" | "exp2" | "log2" | "min" | "max"
            | "clamp" | "fract" | "smoothstep" => name,
            "pow" => {
                self.uses_power = true;
                "ebi_pow"
            }
            "ln" => "log",
            "lerp" => "mix",
            "hypot" => {
                return Ok((
                    Number,
                    format!(
                        "length({})",
                        wgsl_call("vec2f", values.iter().map(|(_, v)| v))
                    ),
                ));
            }
            _ => {
                return scope.fail(
                    format!("'{name}' is not supported inside Ebi shaders"),
                    span,
                );
            }
        };
        Ok((Number, wgsl_call(call, values.iter().map(|(_, v)| v))))
    }
}

const GENERATOR_BINDINGS: &str = "
@group(0) @binding(0) var<storage, read> ika_generator_words: array<u32>;
@group(0) @binding(1) var<storage, read_write> mesh_output: array<u32>;
@group(0) @binding(2) var<uniform> mesh_counts: vec4u;
@group(0) @binding(3) var<storage, read_write> draw_count: atomic<u32>;
";

const GENERATE_VERTEX: &str = "
    let p = result.f1;
    let n = result.f0;
    let position = vec3f(p[0], p[1], p[2]);
    var normal = vec3f(n[0], n[1], n[2]);
    if (!all(abs(position) <= vec3f(3.402823e38f)) || !all(abs(normal) <= vec3f(3.402823e38f))) {
        atomicStore(&draw_count, 0u);
        return;
    }
    let max_component = max(max(abs(normal.x), abs(normal.y)), abs(normal.z));
    if (max_component > 0.0) { normal = normalize(normal / max_component); }
    let offset = id.x * mesh_stride;
    mesh_output[offset + mesh_position] = bitcast<u32>(position.x);
    mesh_output[offset + mesh_position + 1u] = bitcast<u32>(position.y);
    mesh_output[offset + mesh_position + 2u] = bitcast<u32>(position.z);
    mesh_output[offset + mesh_draw] = mesh_counts.w;
    mesh_output[offset + mesh_normal] = pack2x16snorm(normal.xy);
    mesh_output[offset + mesh_normal + 1u] = pack2x16snorm(vec2f(normal.z, 0.0f));
";

const GENERATE_TRIANGLE: &str = "
    let indices = vec3f(result[0], result[1], result[2]);
    if (!all(indices >= vec3f(0.0f)) || !all(indices < vec3f(f32(mesh_counts.y)))
        || !all(indices == floor(indices)) || indices.x == indices.y
        || indices.x == indices.z || indices.y == indices.z) {
        atomicStore(&draw_count, 0u);
        return;
    }
    let offset = id.x * 3u;
    mesh_output[offset] = u32(indices.x);
    mesh_output[offset + 1u] = u32(indices.y);
    mesh_output[offset + 2u] = u32(indices.z);
";

const POWER: &str = "fn ebi_pow(base: f32, exponent: f32) -> f32 {
    if (exponent == 0.0f) { return 1.0f; }
    if (base < 0.0f && exponent == trunc(exponent)) {
        let magnitude = pow(-base, exponent);
        return select(-magnitude, magnitude, exponent % 2.0f == 0.0f);
    }
    return pow(base, exponent);
}

";

fn json_setting<T: serde::Serialize>(value: &T) -> Value {
    Value::String(
        serde_json::to_string(value)
            .expect("shader metadata serializes")
            .into(),
    )
}

fn join_csv(items: impl IntoIterator<Item = impl AsRef<str>>) -> String {
    let mut out = String::new();
    for (index, item) in items.into_iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        out.push_str(item.as_ref());
    }
    out
}

fn wgsl_call(callee: &str, items: impl IntoIterator<Item = impl AsRef<str>>) -> String {
    format!("{callee}({})", join_csv(items))
}

fn option_fields(item: &ShaderType) -> Vec<(String, ShaderType)> {
    vec![
        ("some".into(), ShaderType::Bool),
        ("value".into(), item.clone()),
    ]
}

impl Compiler<'_, '_, '_> {
    fn ensure_helper(&mut self, name: &str, build: impl FnOnce() -> String) {
        if !self.helpers.contains_key(name) {
            self.helpers.insert(name.to_owned(), build());
        }
    }
    fn ensure_convert(&mut self, count: usize, to_array: bool) -> String {
        let (prefix, from, to) = if to_array {
            (
                "ebi_array",
                format!("vec{count}f"),
                format!("array<f32, {count}>"),
            )
        } else {
            (
                "ebi_vec",
                format!("array<f32, {count}>"),
                format!("vec{count}f"),
            )
        };
        let name = format!("{prefix}{count}");
        self.ensure_helper(&name, || {
            let comps = join_csv((0..count).map(|i| format!("value[{i}]")));
            format!("fn {name}(value: {from}) -> {to} {{ return {to}({comps}); }}\n")
        });
        name
    }
    fn declare(&mut self, ty: &ShaderType, source: &str, span: Span) -> Result<(), Diagnostic> {
        use ShaderType::*;
        let fields = match ty {
            Optional(item) if self.mesh => option_fields(item),
            Record(fields) if self.mesh && !fields.is_empty() => fields.clone(),
            Sequence(item, _) if self.mesh => return self.declare(item, source, span),
            List(_) | Number | Bool | Color => return Ok(()),
            Context if !self.mesh => return Ok(()),
            String | Array(_) if self.mesh => return Ok(()),
            Texture | SceneTexture if self.fragment => return Ok(()),
            _ => {
                return Err(Diagnostic::new(
                    "S170",
                    "type is unsupported in this shader target",
                    source,
                    span,
                ));
            }
        };
        for (_, field) in &fields {
            self.declare(field, source, span)?;
        }
        let name = ty.wgsl();
        self.structs.entry(name.clone()).or_insert_with(|| {
            let mut code = format!("struct {name} {{\n");
            for (index, (_, field)) in fields.iter().enumerate() {
                writeln!(code, "    f{index}: {},", field.wgsl()).unwrap();
            }
            code.push_str("}\n");
            code
        });
        Ok(())
    }

    fn array_index(
        &mut self,
        item: &Input,
        array: &str,
        index: &Expr,
        scope: &mut Scope<'_>,
        locals: &Locals,
    ) -> Result<(ShaderType, String), Diagnostic> {
        let span = index.span;
        let index = self.expression(index, scope, locals)?.1;
        let stride = item.width().map_err(|error| scope.error(error, span))?;
        self.optional_index(
            IndexCode {
                item: ShaderType::from(item.clone()),
                array_type: "vec4u".into(),
                value: array.into(),
                count: "f32(buffer_value.y)".into(),
                read: load_input(item, &format!("buffer_value.x + u32(index) * {stride}u")),
                index,
                key: format!("storage_{item:?}"),
            },
            scope.module,
            span,
        )
    }

    fn optional_index(
        &mut self,
        code: IndexCode,
        module: &str,
        span: Span,
    ) -> Result<(ShaderType, String), Diagnostic> {
        let IndexCode {
            item,
            array_type,
            value,
            count,
            read,
            index,
            key,
        } = code;
        let optional = ShaderType::Optional(Box::new(item));
        self.declare(&optional, module, span)?;
        let ty = optional.wgsl();
        let name = format!("ebi_index_{}", ebi_core::digest(key.as_bytes()));
        self.ensure_helper(&name, || {
            format!(
                "fn {name}(buffer_value: {array_type}, index: f32) -> {ty} {{
    if (index >= 0.0f && index < {count} && index == floor(index)) {{
        return {ty}(true, {read});
    }}
    var missing: {ty};
    return missing;
}}\n"
            )
        });
        Ok((optional, format!("{name}({value}, {index})")))
    }

    fn unwrap(
        &mut self,
        option: &Expr,
        default: &Expr,
        scope: &mut Scope<'_>,
        locals: &Locals,
        span: Span,
    ) -> Result<(ShaderType, String), Diagnostic> {
        let (ty, option) = self.expression(option, scope, locals)?;
        let ShaderType::Optional(item) = &ty else {
            return scope.fail("shader unwrap requires an Option", span);
        };
        let (_, default) = self.expression(default, scope, locals)?;
        let result = item.wgsl();
        let ty = ty.wgsl();
        let name = format!("ebi_unwrap_{ty}");
        self.ensure_helper(&name, || {
            format!(
                "fn {name}(option: {ty}, fallback: {result}) -> {result} {{
    if (option.f0) {{ return option.f1; }}
    return fallback;
}}\n"
            )
        });
        Ok(((**item).clone(), format!("{name}({option}, {default})")))
    }

    fn literal(&mut self, value: &Value) -> Result<(ShaderType, String), String> {
        use ShaderType::*;
        match value {
            Value::Number(number) if self.mesh => {
                let value = ebi_core::math::to_f64(number.value)? as f32;
                if !value.is_finite() {
                    return Err("shader literal exceeds f32 range".into());
                }
                Ok((Number, format!("{value:?}f")))
            }
            Value::String(value) if self.mesh => {
                let offset = self.strings.len();
                if offset.saturating_add(value.len()) > MAX_WORDS {
                    return Err("shader string constants exceed the buffer limit".into());
                }
                self.strings.extend_from_slice(value.as_bytes());
                Ok((
                    String,
                    format!(
                        "vec3u(ebi_word(0u) + {offset}u, {}u, {}u)",
                        value.len(),
                        value.chars().count()
                    ),
                ))
            }
            Value::Bool(value) => Ok((Bool, value.to_string())),
            Value::Number(_) | Value::Fraction(_) => {
                Ok((Number, format!("{:?}f", shader::scalar(value.number()?)?)))
            }
            Value::Color(color) => {
                let [r, g, b, a] = color.srgba()?;
                Ok((Color, format!("vec4f({r:?}f, {g:?}f, {b:?}f, {a:?}f)")))
            }
            Value::List(values) => {
                let ty = List(values.len());
                let items = values
                    .iter()
                    .map(|value| shader::scalar(value.number()?).map(|v| format!("{v:?}f")))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok((ty.clone(), wgsl_call(&ty.wgsl(), items)))
            }
            _ => Err("shader captures must be Numbers, Bools, Colors, or fixed numeric lists; bind live values to the entry shader".into()),
        }
    }

    fn write_mesh_helpers(&self, source: &mut String, stage: Stage) {
        for declaration in self.structs.values() {
            source.push_str(declaration);
        }
        let local = match stage {
            Stage::Vertex => "ika_vertex_words",
            Stage::Fragment => "ika_fragment_words",
            Stage::GenerateVertices | Stage::GenerateTriangles => "ika_generator_words",
        };
        if stage.generated() {
            writeln!(
                source,
                "fn ebi_word(index: u32) -> u32 {{ return {local}[index]; }}"
            )
            .unwrap();
        } else {
            writeln!(source, "fn ebi_word(index: u32) -> u32 {{
    if ((index & {VERTEX_ADDRESS}u) != 0u) {{ return ika_vertex_words[index & ~{VERTEX_ADDRESS}u]; }}
    return {local}[index];
}}").unwrap();
        }
        source.push_str(
            "fn ebi_string_equal(a: vec3u, b: vec3u) -> bool {
    if (a.y != b.y) { return false; }
    for (var i = 0u; i < a.y; i++) {
        if (ebi_word(a.x + i) != ebi_word(b.x + i)) { return false; }
    }
    return true;
}

",
        );
        self.write_functions(source);
    }

    fn write_functions(&self, source: &mut String) {
        if self.uses_power {
            source.push_str(POWER);
        }
        for helper in self.helpers.values() {
            source.push_str(helper);
        }
        source.push_str(&self.source);
    }
}

#[derive(Default)]
struct StageIo {
    smooth: Vec<String>,
    flat: Vec<String>,
}

impl StageIo {
    fn walk(&mut self, input: &Input, value: Option<&str>, interpolate: bool) -> String {
        let field = |index| value.map(|value| format!("({value}).f{index}"));
        let element = |index| value.map(|value| format!("({value})[{index}u]"));
        let ty = ShaderType::from(input.clone()).wgsl();
        match input {
            Input::Scalar(_) => self.float(value, interpolate),
            Input::Texture | Input::SceneTexture => {
                unreachable!("textures cannot be mesh varyings")
            }
            Input::Bool => {
                let bits = value.map(|value| format!("select(0u, 1u, {value})"));
                format!("({} != 0u)", self.component(bits, false))
            }
            Input::Color => wgsl_call(
                &ty,
                (0..4).map(|i| self.float(element(i).as_deref(), interpolate)),
            ),
            Input::String | Input::Array(_) | Input::DynamicList(_) => {
                let width = if *input == Input::String { 3 } else { 4 };
                wgsl_call(&ty, (0..width).map(|i| self.component(element(i), false)))
            }
            Input::Record(fields) => wgsl_call(
                &ty,
                fields
                    .iter()
                    .enumerate()
                    .map(|(i, (_, input))| self.walk(input, field(i).as_deref(), interpolate)),
            ),
            Input::List(item, count) => wgsl_call(
                &ty,
                (0..*count).map(|i| self.walk(item, element(i).as_deref(), interpolate)),
            ),
            Input::Optional(item) => {
                let some = self.walk(&Input::Bool, field(0).as_deref(), false);
                let value = self.walk(item, field(1).as_deref(), false);
                format!("{ty}({some}, {value})")
            }
        }
    }

    fn float(&mut self, value: Option<&str>, interpolate: bool) -> String {
        if interpolate {
            self.component(value.map(str::to_owned), true)
        } else {
            let word = self.component(value.map(|value| format!("bitcast<u32>({value})")), false);
            format!("bitcast<f32>({word})")
        }
    }

    fn component(&mut self, value: Option<String>, interpolate: bool) -> String {
        let (lanes, name) = if interpolate {
            (&mut self.smooth, "smooth")
        } else {
            (&mut self.flat, "flat")
        };
        let index = lanes.len();
        lanes.push(value.unwrap_or_default());
        format!("{name}{}[{}u]", index / 4, index % 4)
    }

    fn vertex_values(&self) -> String {
        join_csv(
            [(&self.smooth, "vec4f", "0.0f"), (&self.flat, "vec4u", "0u")]
                .into_iter()
                .flat_map(|(lanes, vector, zero)| {
                    (0..VARYING_COMPONENTS).step_by(4).map(move |start| {
                        wgsl_call(
                            vector,
                            (start..start + 4).map(|i| lanes.get(i).map_or(zero, String::as_str)),
                        )
                    })
                }),
        )
    }
}

fn load_input(input: &Input, offset: &str) -> String {
    let read = |index| format!("ebi_word(({offset}) + {index}u)");
    let ty = || ShaderType::from(input.clone()).wgsl();
    match input {
        Input::Scalar(_) => format!("bitcast<f32>({})", read(0)),
        Input::Texture | Input::SceneTexture => read(0),
        Input::Bool => format!("({} != 0u)", read(0)),
        Input::String => wgsl_call("vec3u", (0..3).map(read)),
        Input::Color | Input::Array(_) | Input::DynamicList(_) => {
            let vector = wgsl_call("vec4u", (0..4).map(read));
            if *input == Input::Color {
                format!("bitcast<vec4f>({vector})")
            } else {
                vector
            }
        }
        Input::Optional(item) => format!(
            "{}({} != 0u, {})",
            ty(),
            read(0),
            load_input(item, &format!("({offset}) + 1u"))
        ),
        Input::Record(fields) => {
            let mut field_offset = 0;
            wgsl_call(
                &ty(),
                fields.iter().map(|(_, field)| {
                    let value = load_input(field, &format!("({offset}) + {field_offset}u"));
                    field_offset += field.width().expect("checked shader layout");
                    value
                }),
            )
        }
        Input::List(item, count) => {
            let stride = item.width().expect("checked shader layout");
            wgsl_call(
                &ty(),
                (0..*count).map(|i| load_input(item, &format!("({offset}) + {}u", i * stride))),
            )
        }
    }
}

fn block_returns(statements: &[Statement]) -> bool {
    statements.iter().any(|s| match &s.kind {
        StatementKind::Return(_) => true,
        StatementKind::If { yes, no, .. } => block_returns(yes) || block_returns(no),
        _ => false,
    })
}
