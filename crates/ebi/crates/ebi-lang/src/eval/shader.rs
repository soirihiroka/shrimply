//! Lower the checked, pure Ebi functions reachable from a texture entry point.
use super::*;
use crate::textures::{
    CONTEXT_FIELDS, ShaderTarget, ShaderType, pixel_shader, shader_function, shader_type,
};
use ebi_core::math::texture::shader;
use std::fmt::Write as _;

type Locals = BTreeMap<String, (ShaderType, String)>;

struct Scope<'a> {
    module: &'a str,
    captures: Env,
    work: u64,
}
impl Scope<'_> {
    fn error(&self, message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic::new("S170", message, self.module, span)
    }
}

struct FunctionCode {
    name: String,
    result: ShaderType,
    work: u64,
}

struct Compiler<'a, 'b, 'c> {
    runtime: &'a mut Runtime<'b, 'c>,
    source: String,
    functions: BTreeMap<String, Option<FunctionCode>>,
    next_local: usize,
    uses_power: bool,
}

pub(super) struct ShaderProgram {
    pub source: Value,
    pub settings: [(&'static str, Value); 2],
    pub bound: Values,
}

impl Runtime<'_, '_> {
    pub(super) fn shader_program(
        &mut self,
        shader_value: &Value,
        span: Span,
        target: ShaderTarget,
    ) -> Result<ShaderProgram, Diagnostic> {
        let Value::Function { key, .. } = shader_value else {
            return Err(self.error("S170", "expected a declared shader function", span));
        };
        let group = self
            .function_group(key)
            .filter(|group| group.clauses.len() == 1)
            .filter(|group| {
                self.callable_signature(group)
                    .is_some_and(|signature| pixel_shader(&signature))
            })
            .cloned()
            .ok_or_else(|| {
                self.error(
                    "S170",
                    "expected a checked shader from ShaderContext to Color",
                    span,
                )
            })?;
        let signature = crate::analysis::remaining_signature(
            self.function_signature(&group.clauses[0])
                .expect("checked shader"),
            &group.types,
            |_| false,
        );
        let dpi = Value::Number(Number {
            value: Fraction::from(self.animation.dpi),
            unit: Unit::Number,
        });
        let mut compiler = Compiler {
            runtime: self,
            source: String::new(),
            functions: BTreeMap::new(),
            next_local: 0,
            uses_power: false,
        };
        let module = compiler.runtime.module.clone();
        let entry = compiler.function(key, &module, span)?;
        let (entry_name, entry_work) = (entry.name.clone(), entry.work);
        let mut arguments = signature
            .parameters
            .iter()
            .map(|parameter| {
                if group.bound.contains_key(&parameter.name) {
                    String::new()
                } else {
                    "ctx".to_owned()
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
        let mut offset = 1;
        let mut loads = String::new();
        let material = target == ShaderTarget::Material;
        let input_limit = if material {
            ebi_core::material::SHADER_INPUT_COMPONENTS
        } else {
            shader::MAX_INPUT_COMPONENTS
        };
        let read = |index: usize| {
            if material {
                format!("param({}u)[{}u]", index / 4, index % 4)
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
                ShaderType::Context => {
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
                ShaderType::Color | ShaderType::List(_) => format!(
                    "{}({})",
                    ty.wgsl(),
                    (offset..offset + components)
                        .map(read)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                ShaderType::Context => unreachable!("checked shader input"),
            };
            writeln!(loads, "    // {name}: {components} f32 component(s) at offset {offset}\n    let input_{offset} = {expression};").unwrap();
            arguments[position] = format!("input_{offset}");
            offset += components;
        }

        let mut source = String::new();
        if !material {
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
        if compiler.uses_power {
            source.push_str(
                "fn ebi_pow(base: f32, exponent: f32) -> f32 {
    if (exponent == 0.0f) { return 1.0f; }
    if (base < 0.0f && exponent == trunc(exponent)) {
        let magnitude = pow(-base, exponent);
        return select(-magnitude, magnitude, exponent % 2.0f == 0.0f);
    }
    return pow(base, exponent);
}

",
            );
        }
        source.push_str(&compiler.source);
        if material {
            source.push_str(
                "fn material(input: SurfaceInput) -> vec4f {
    let uv = input.uv;
    let size = max(input.bounds.zw - input.bounds.xy, vec2f(1.0e-6f));
",
            );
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
        if material {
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
            settings: [
                (
                    "work",
                    Value::Number(Number {
                        value: Fraction::from(work),
                        unit: Unit::Number,
                    }),
                ),
                ("dpi", dpi),
            ],
            bound: group.bound.clone(),
        })
    }
}

impl ShaderType {
    fn wgsl(self) -> String {
        match self {
            Self::Number => "f32".into(),
            Self::Bool => "bool".into(),
            Self::Color => "vec4f".into(),
            Self::List(count) => format!("array<f32, {count}>"),
            Self::Context => "EbiShaderContext".into(),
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
            let mut locals = Locals::new();
            let mut parameters = Vec::new();
            for (index, parameter) in signature.parameters.iter().enumerate() {
                let ty = shader_type(&parameter.ty).expect("checked shader parameter");
                let local = format!("arg_{index}");
                parameters.push(format!("{local}: {}", ty.wgsl()));
                locals.insert(parameter.name.clone(), (ty, local));
            }

            let name = format!("ebi_fn_{}", self.functions.len());
            self.functions.insert(key.to_owned(), None);
            self.runtime.record_function(key, &group);
            let mut scope = Scope {
                module: &function.module,
                captures: group
                    .captures
                    .clone()
                    .or_else(|| self.runtime.globals.get(&function.module).cloned())
                    .unwrap_or_default(),
                work: 0,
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
                    writeln!(out, "{indent}if ({condition}) {{").unwrap();
                    self.block(yes, scope, locals.clone(), out, depth + 1)?;
                    if !no.is_empty() {
                        writeln!(out, "{indent}}} else {{").unwrap();
                        self.block(no, scope, locals.clone(), out, depth + 1)?;
                    }
                    writeln!(out, "{indent}}}").unwrap();
                }
                _ => {
                    return Err(scope.error(
                        "shaders support let bindings, if statements, and return",
                        statement.span,
                    ));
                }
            }
        }
        Ok(())
    }

    fn capture(&mut self, expr: &Expr, scope: &Scope<'_>) -> Result<Value, Diagnostic> {
        let binding = match &expr.kind {
            ExprKind::Name(name) => {
                if let Some(declaration) = prelude::values().get(name.as_str()) {
                    return Ok(declaration.value.clone());
                }
                scope.captures.get(name)
            }
            ExprKind::Member(base, name) => match &base.kind {
                ExprKind::Name(alias) => match scope.captures.get(alias) {
                    Some(Binding::Module(module)) => self
                        .runtime
                        .globals
                        .get(module)
                        .and_then(|values| values.get(name)),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        }
        .cloned();
        let Some(binding @ (Binding::Value(_) | Binding::Deferred(_))) = binding else {
            return Err(scope.error(
                "expected a static shader capture; bind changing values as sig parameters",
                expr.span,
            ));
        };
        if matches!(binding, Binding::Value(Value::Signal(_))) {
            return Err(scope.error("bind signals as shader parameters", expr.span));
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
        scope.work = scope.work.saturating_add(1);
        self.runtime.work(expr.span)?;
        let error = |message| Diagnostic::new("S170", message, scope.module, expr.span);
        use ShaderType::*;
        match &expr.kind {
            ExprKind::Number(raw) => ebi_core::Number::parse(raw)
                .and_then(|number| literal(&Value::Number(number)))
                .map_err(|message| scope.error(message, expr.span)),
            ExprKind::Bool(value) => Ok((Bool, value.to_string())),
            ExprKind::Name(name) if locals.contains_key(name) => Ok(locals[name].clone()),
            ExprKind::Name(_) | ExprKind::Member(_, _) => {
                if let ExprKind::Member(base, field) = &expr.kind
                    && let ExprKind::Name(name) = &base.kind
                    && let Some((Context, value)) = locals.get(name)
                    && let Some((field, ty, _)) = CONTEXT_FIELDS
                        .into_iter()
                        .find(|(name, _, _)| field == name)
                {
                    return Ok((ty, format!("({value}).{field}")));
                }
                if let ExprKind::Member(base, field) = &expr.kind
                    && let ExprKind::Call { callee, args, .. } = &base.kind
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
                let value = self.capture(expr, scope)?;
                literal(&value).map_err(|message| scope.error(message, expr.span))
            }
            ExprKind::Unary(op, value) => {
                let (ty, value) = self.expression(value, scope, locals)?;
                match (op.as_str(), ty) {
                    ("+", Number) => Ok((ty, value)),
                    ("-", Number) => Ok((ty, format!("(-({value}))"))),
                    ("not" | "!", Bool) => Ok((ty, format!("(!{value})"))),
                    _ => Err(error("unsupported unary shader operator")),
                }
            }
            ExprKind::Binary(op, left, right) => {
                let (a, lhs) = self.expression(left, scope, locals)?;
                let (b, rhs) = self.expression(right, scope, locals)?;
                match (op.as_str(), a, b) {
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
                    ("and", Bool, Bool) => Ok((Bool, format!("({lhs} && {rhs})"))),
                    ("or", Bool, Bool) => Ok((Bool, format!("({lhs} || {rhs})"))),
                    _ => Err(error("unsupported binary shader operator")),
                }
            }
            ExprKind::Index(value, index) => {
                let (ty, value) = self.expression(value, scope, locals)?;
                if let List(count) = ty
                    && let Some(index) = crate::list_functions::constant_count(Some(index), None)
                    && index < count
                {
                    Ok((Number, format!("({value})[{index}u]")))
                } else {
                    Err(error("shader list indices must be constant and in bounds"))
                }
            }
            ExprKind::Call { callee, args, .. } => {
                let args = self.runtime.call_arguments(scope.module, expr, args);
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
                    literal(value).map_err(|message| scope.error(message, span))?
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
            return Ok((
                function.result,
                format!("{}({})", function.name, arguments(values)),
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
                .and_then(|color| literal(&Value::Color(color)))
                .map_err(|message| scope.error(message, span));
        }
        let mut values = Vec::new();
        for argument in ordered.into_iter().flatten() {
            values.push(self.expression(argument, scope, locals)?);
        }
        use ShaderType::*;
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
                return Ok((Color, format!("vec4f({})", arguments(values))));
            }
            "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "atan2" | "abs" | "floor"
            | "ceil" | "trunc" | "sign" | "sqrt" | "exp" | "exp2" | "log2" | "min" | "max"
            | "clamp" => name,
            "pow" => {
                self.uses_power = true;
                "ebi_pow"
            }
            "ln" => "log",
            "lerp" => "mix",
            "hypot" => return Ok((Number, format!("length(vec2f({}))", arguments(values)))),
            _ => {
                return Err(scope.error(
                    format!("'{name}' is not supported inside Ebi shaders"),
                    span,
                ));
            }
        };
        Ok((Number, format!("{call}({})", arguments(values))))
    }
}

fn arguments(values: Vec<(ShaderType, String)>) -> String {
    values
        .into_iter()
        .map(|(_, value)| value)
        .collect::<Vec<_>>()
        .join(", ")
}

fn literal(value: &Value) -> Result<(ShaderType, String), String> {
    use ShaderType::*;
    match value {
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
            let values = values.iter().map(|value| {
                shader::scalar(value.number()?).map(|value| format!("{value:?}f"))
            }).collect::<Result<Vec<_>, _>>()?;
            Ok((ty, format!("{}({})", ty.wgsl(), values.join(", "))))
        }
        _ => Err("shader captures must be Numbers, Bools, Colors, or fixed numeric lists; bind live values to the entry shader".into()),
    }
}
