use crate::{Element, Geometry, Value};
use std::{
    collections::BTreeMap,
    mem::{size_of, size_of_val},
    sync::{Arc, Weak},
};

struct SharedSet<T: ?Sized>(imbl::OrdMap<usize, Weak<T>>);
impl<T: ?Sized> Clone for SharedSet<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
impl<T: ?Sized> std::fmt::Debug for SharedSet<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
impl<T: ?Sized> Default for SharedSet<T> {
    fn default() -> Self {
        Self(imbl::OrdMap::new())
    }
}
impl<T: ?Sized> SharedSet<T> {
    const ENTRY_BYTES: usize =
        size_of::<imbl::OrdMap<usize, Weak<T>>>() + size_of::<(usize, Weak<T>)>();
    fn key(value: &Arc<T>) -> usize {
        Arc::as_ptr(value) as *const () as usize
    }
    fn contains(&self, value: &Arc<T>) -> bool {
        self.0
            .get(&Self::key(value))
            .and_then(Weak::upgrade)
            .is_some_and(|existing| Arc::ptr_eq(&existing, value))
    }
    fn insert(&mut self, value: &Arc<T>) {
        self.0.insert(Self::key(value), Arc::downgrade(value));
    }
    fn entry_bytes(&self) -> usize {
        Self::ENTRY_BYTES
    }
    fn metadata_bytes(&self) -> usize {
        self.0.len() * Self::ENTRY_BYTES
    }
}

const FONT_ENTRY_BYTES: usize =
    SharedSet::<Vec<u8>>::ENTRY_BYTES + size_of::<Vec<u8>>() + size_of::<(usize, usize)>();
const BYTE_ERROR: &str = "generated value byte budget exceeded";
const ITEM_ERROR: &str = "generated value item budget exceeded";

macro_rules! budget_sets {
    ($($field:ident : $ty:ty),* $(,)?) => {
        /// COW allocation guards for shared font, text, media and captured type payloads.
        /// Weak guards preserve allocation identity without keeping expired payloads alive.
        #[derive(Clone, Debug, Default)]
        pub struct Budget {
            assets: SharedSet<Vec<u8>>,
            $($field: SharedSet<$ty>,)*
            shared_visits: u64,
            minimum_depth: Option<usize>,
        }
        impl Budget {
            pub fn metadata_bytes(&self) -> usize {
                self.assets.0.len() * FONT_ENTRY_BYTES $(+ self.$field.metadata_bytes())*
            }
        }
    };
}
budget_sets! {
    media: crate::media::Asset,
    icons: crate::media::Icon,
    text: str,
    range_origins: crate::code::view::RangeOrigin,
    type_environments: BTreeMap<String, crate::Type>,
    plans: crate::plan::Animation,
    textures: crate::math::texture::Texture,
    curves: crate::curve::Curve,
}
/// Cost independent of the caller's shared-resource receipt set.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cost {
    pub bytes: usize,
    pub items: usize,
    pub depth: usize,
}
impl Budget {
    fn shared(&mut self) {
        self.shared_visits = self
            .shared_visits
            .checked_add(1)
            .expect("shared resource visit counter overflow");
    }
    fn observe_depth(&mut self, depth: usize) {
        self.minimum_depth = Some(self.minimum_depth.map_or(depth, |old| old.min(depth)));
    }
    /// Charge a captured immutable type environment once per COW execution budget.
    pub fn charge_types(
        &mut self,
        types: &Arc<BTreeMap<String, crate::Type>>,
        bytes: &mut usize,
    ) -> Result<(), String> {
        if types.is_empty() || self.type_environments.contains(types) {
            return Ok(());
        }
        let mut remaining = *bytes;
        let error = "captured type environment exceeds the retained-data budget";
        for (name, ty) in types.iter() {
            crate::type_budget::charge(ty, &mut remaining)?;
            sub_budget(&mut remaining, name.len() + size_of::<String>(), error)?;
        }
        sub_budget(
            &mut remaining,
            self.type_environments.entry_bytes()
                + size_of::<BTreeMap<String, crate::Type>>()
                + 2 * size_of::<usize>(),
            error,
        )?;
        *bytes = remaining;
        self.type_environments.insert(types);
        Ok(())
    }
}

fn sub_budget(target: &mut usize, amount: usize, error: &str) -> Result<(), String> {
    *target = target.checked_sub(amount).ok_or(error)?;
    Ok(())
}

fn take_value(
    value: &Value,
    bytes: &mut usize,
    items: &mut usize,
    depth: usize,
) -> Result<(), String> {
    if depth == 0 {
        return Err("generated value nesting limit exceeded".into());
    }
    sub_budget(bytes, size_of_val(value), BYTE_ERROR)?;
    sub_budget(items, 1, ITEM_ERROR)
}

/// Charge generated values before retaining or copying them into expression caches.
/// Traversal itself stops at the configured limits; no serialization allocation.
#[inline]
pub fn charge(
    value: &Value,
    bytes: &mut usize,
    items: &mut usize,
    max_depth: usize,
) -> Result<(), String> {
    charge_inline(value, bytes, items, max_depth).unwrap_or_else(|| {
        charge_with_budget(value, bytes, items, max_depth, &mut Budget::default())
    })
}

/// Inline values need just the root charge, without a traversal or shared-resource budget.
#[inline]
pub fn charge_inline(
    value: &Value,
    bytes: &mut usize,
    items: &mut usize,
    max_depth: usize,
) -> Option<Result<(), String>> {
    matches!(
        value,
        Value::Number(_) | Value::Fraction(_) | Value::Bool(_) | Value::None | Value::Unit
    )
    .then(|| take_value(value, bytes, items, max_depth))
}

struct Cursor<'a> {
    bytes: &'a mut usize,
    items: &'a mut usize,
    budget: &'a mut Budget,
}

impl Cursor<'_> {
    fn sub(&mut self, size: usize, error: &str) -> Result<(), String> {
        sub_budget(self.bytes, size, error)
    }
    fn sub_bytes(&mut self, size: usize) -> Result<(), String> {
        self.sub(size, BYTE_ERROR)
    }
    fn sub_items(&mut self, count: usize, error: &str) -> Result<(), String> {
        sub_budget(self.items, count, error)
    }
    fn take(&mut self, size: usize) -> Result<(), String> {
        self.sub_bytes(size)?;
        self.sub_items(1, ITEM_ERROR)
    }
    fn charge_once<T: ?Sized>(
        &mut self,
        set: impl Fn(&mut Budget) -> &mut SharedSet<T>,
        value: &Arc<T>,
        charge: impl FnOnce(&mut Self, usize) -> Result<(), String>,
    ) -> Result<(), String> {
        self.budget.shared();
        if set(self.budget).contains(value) {
            return Ok(());
        }
        charge(self, SharedSet::<T>::ENTRY_BYTES)?;
        set(self.budget).insert(value);
        Ok(())
    }
    fn shared_text(&mut self, text: &Arc<str>) -> Result<(), String> {
        self.charge_once(
            |b| &mut b.text,
            text,
            |c, entry| c.take(entry + size_of::<(usize, usize)>() + text.len()),
        )
    }
    fn charge_texture(
        &mut self,
        texture: &Arc<crate::math::texture::Texture>,
    ) -> Result<(), String> {
        self.charge_once(
            |b| &mut b.textures,
            texture,
            |c, entry| c.take(entry + size_of_val(texture.as_ref()) + texture.retained_bytes()),
        )
    }
    fn json(&mut self, value: &serde_json::Value, depth: usize) -> Result<(), String> {
        if depth == 0 {
            return Err("generated value nesting limit exceeded".into());
        }
        self.budget.observe_depth(depth);
        self.take(size_of_val(value))?;
        match value {
            serde_json::Value::String(s) => self.sub_bytes(s.len())?,
            serde_json::Value::Array(values) => {
                for value in values {
                    self.json(value, depth - 1)?;
                }
            }
            serde_json::Value::Object(values) => {
                for (key, value) in values.iter() {
                    self.sub_bytes(key.len())?;
                    self.json(value, depth - 1)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn plan(&mut self, value: &Arc<crate::plan::Animation>, depth: usize) -> Result<(), String> {
        if depth == 0 {
            return Err("animation plan nesting limit exceeded".into());
        }
        self.budget.observe_depth(depth);
        self.charge_once(
            |b| &mut b.plans,
            value,
            |c, entry| {
                c.take(
                    entry + size_of::<crate::plan::Animation>() + size_of::<crate::plan::Node>(),
                )?;
                if let Some(origin) = &value.origin {
                    c.shared_text(&origin.location.source)?;
                    if let Some(binding) = &origin.binding {
                        c.shared_text(binding)?;
                    }
                }
                use crate::plan::Node;
                match value.node.as_ref() {
                    Node::Element(element) => {
                        c.visit(&Value::Element(element.clone()), depth - 1)?
                    }
                    Node::Container(children)
                    | Node::Scope { children, .. }
                    | Node::Effect { children, .. } => {
                        if let Node::Scope { elements, .. } = value.node.as_ref() {
                            for element in elements {
                                c.visit(&Value::Element(element.clone()), depth - 1)?;
                            }
                        }
                        if let Node::Effect { effect, .. } = value.node.as_ref() {
                            c.shared_text(&effect.operation)?;
                            for (key, arg) in &effect.arguments {
                                c.take(key.len())?;
                                c.visit(arg, depth - 1)?;
                            }
                        }
                        for child in children {
                            c.plan(child, depth - 1)?;
                        }
                    }
                    Node::Cell { to, curve, .. } => {
                        c.visit(to, depth - 1)?;
                        if let Some(curve) = curve {
                            c.visit(&Value::Curve(curve.clone()), depth - 1)?;
                        }
                    }
                    Node::Repeat { animation, .. } => c.plan(animation, depth - 1)?,
                    Node::Hold(_) | Node::Page => {}
                }
                Ok(())
            },
        )
    }
    fn code_range(&mut self, range: &crate::code::view::Range) -> Result<(), String> {
        let Some(origin) = &range.origin else {
            return Ok(());
        };
        self.charge_once(
            |b| &mut b.range_origins,
            origin,
            |c, entry| {
                c.take(entry + size_of_val(origin.as_ref()) + size_of::<(usize, usize)>())?;
                c.shared_text(&origin.owner)?;
                c.shared_text(&origin.revision)?;
                if let Some(scope) = &origin.scope_id {
                    c.shared_text(scope)?;
                }
                Ok(())
            },
        )
    }
    fn code_options(
        &mut self,
        options: &crate::code::view::Options,
        depth: usize,
    ) -> Result<(), String> {
        self.visit(&Value::Font(options.font.clone()), depth)?;
        for span in &options.spans {
            self.code_range(&span.range)?;
        }
        let metadata = size_of_val(options)
            + size_of_val(options.spans.as_slice())
            + options
                .theme
                .styles
                .iter()
                .map(|(key, style)| key.len() + size_of_val(style))
                .sum::<usize>();
        self.take(metadata)
    }
    fn element(&mut self, value: &Element, depth: usize) -> Result<(), String> {
        if depth == 0 {
            return Err("generated element nesting limit exceeded".into());
        }
        self.budget.observe_depth(depth);
        self.take(size_of_val(value) + value.id.len())?;
        if let Some(material) = value.layout.material.as_deref() {
            self.take(size_of_val(material))?;
            if let crate::Material::Shader { source, .. } = material {
                self.shared_text(source)?;
            }
        }
        if let Some(ripple) = value.layout.ripple.as_deref() {
            self.take(size_of_val(ripple))?;
        }
        if let Some(face) = &value.layout.spatial_face {
            self.take(
                size_of_val(face.positions.as_slice()) + size_of_val(face.normals.as_slice()),
            )?;
        }
        if let Some(path) = &value.layout.spatial_path {
            self.take(size_of_val(path.as_slice()))?;
        }
        if let Some(plot) = &value.layout.plot {
            self.take(plot.source_bytes())?;
        }
        if let Some(formula) = &value.layout.latex {
            self.take(size_of_val(formula.as_ref()))?;
            self.shared_text(&formula.source)?;
        }
        if !value.layout.text.cursors.is_empty() {
            self.take(size_of_val(value.layout.text.cursors.as_ref()))?;
        }
        for cursor in value.layout.text.cursor_elements.iter() {
            self.element(cursor, depth - 1)?;
        }
        if let crate::Paint::LinearGradient { stops, .. } = &value.fill {
            self.sub(
                size_of_val(stops.as_ref()),
                "gradient paint exceeds generated value byte budget",
            )?;
        }
        if let Some(stroke) = &value.stroke
            && let crate::Paint::LinearGradient { stops, .. } = &stroke.paint
        {
            self.sub(
                size_of_val(stops.as_ref()),
                "gradient border exceeds generated value byte budget",
            )?;
        }
        match value.geometry.as_ref() {
            Geometry::Media { asset, .. } => self.charge_once(
                |b| &mut b.media,
                asset,
                |c, entry| {
                    c.take(entry + size_of_val(asset.as_ref()) + asset.fingerprint().len())?;
                    match asset.source() {
                        crate::media::Source::Encoded(data) => c.take(data.len()),
                        crate::media::Source::Icon(icon) => c.charge_once(
                            |b| &mut b.icons,
                            icon,
                            |c, entry| c.take(entry + icon.retained_bytes()),
                        ),
                        crate::media::Source::Texture(texture) => c.charge_texture(texture),
                        crate::media::Source::Shader(shader) => {
                            c.take(size_of_val(shader.as_ref()) + shader.kernel.bytes())
                        }
                        crate::media::Source::Kernel(kernel) => c.take(kernel.bytes()),
                        crate::media::Source::Video(video) => {
                            c.take(size_of_val(video) + video.revision.len())
                        }
                    }
                },
            )?,
            Geometry::Box { children, .. } => {
                for child in children {
                    self.element(child, depth - 1)?;
                }
            }
            Geometry::Code {
                document,
                options,
                presentation,
                children,
                ..
            } => {
                self.visit(&Value::Code(document.clone()), depth - 1)?;
                self.code_options(options, depth - 1)?;
                if let Some(presentation) = presentation {
                    let mut previous: Option<&crate::code::view::Snapshot> = None;
                    for snapshot in [&presentation.from, &presentation.to] {
                        if !Arc::ptr_eq(document, &snapshot.document)
                            && previous.is_none_or(|other| {
                                !Arc::ptr_eq(&other.document, &snapshot.document)
                            })
                        {
                            self.visit(&Value::Code(snapshot.document.clone()), depth - 1)?;
                        }
                        if !Arc::ptr_eq(options, &snapshot.options)
                            && previous
                                .is_none_or(|other| !Arc::ptr_eq(&other.options, &snapshot.options))
                        {
                            self.code_options(&snapshot.options, depth - 1)?;
                        }
                        for range in snapshot.selection.iter() {
                            self.code_range(range)?;
                        }
                        let metadata = size_of_val(snapshot.as_ref())
                            + snapshot
                                .folded
                                .iter()
                                .map(|id| size_of_val(id) + id.len())
                                .sum::<usize>()
                            + size_of_val(snapshot.selection.as_ref());
                        self.take(metadata)?;
                        previous = Some(snapshot.as_ref());
                    }
                    self.take(size_of_val(presentation))?;
                }
                for child in children {
                    self.element(child, depth - 1)?;
                }
            }
            Geometry::Outline { outline, .. } => self.take(size_of_val(outline.as_slice()))?,
            Geometry::Path { segments, .. } => self.take(size_of_val(segments.as_slice()))?,
            Geometry::Text {
                text,
                font,
                outline,
                edit,
                ..
            } => {
                self.visit(&Value::Font(font.clone()), depth - 1)?;
                self.shared_text(text)?;
                self.sub_bytes(outline.len() * size_of::<crate::TextSegment>())?;
                if let Some(edit) = edit {
                    let target = &edit.presentation.to;
                    self.shared_text(&target.document.text)?;
                    self.visit(&Value::Font(target.options.font.clone()), depth - 1)?;
                    for fragment in &edit.fragments {
                        self.element(fragment, depth - 1)?;
                    }
                }
            }
            Geometry::Polygon { points } | Geometry::Polyline { points, .. } => {
                self.sub_bytes(size_of_val(points.as_slice()))?;
            }
            _ => {}
        }
        Ok(())
    }
    fn visit(&mut self, value: &Value, depth: usize) -> Result<(), String> {
        take_value(value, self.bytes, self.items, depth)?;
        self.budget.observe_depth(depth);
        match value {
            Value::Texture(texture) => self.charge_texture(texture)?,
            Value::Shader(kernel) => self.take(kernel.bytes())?,
            Value::Curve(curve) => self.charge_once(
                |b| &mut b.curves,
                curve,
                |c, entry| c.take(entry + curve.resident_bytes()),
            )?,
            Value::DataFrame(frame) => {
                self.sub(
                    frame.retained_bytes,
                    "DataFrame plan metadata exceeds generated value byte budget",
                )?;
                self.sub_items(
                    frame.retained_items,
                    "DataFrame retained input exceeds generated value item budget",
                )?;
            }
            Value::Series(series) => {
                self.sub(
                    series
                        .frame
                        .retained_bytes
                        .saturating_add(series.expression_bytes),
                    "Series expression and retained input exceed generated value byte budget",
                )?;
                self.sub_items(
                    series.frame.retained_items.saturating_add(series.nodes),
                    "Series expression and retained input exceed generated value item budget",
                )?;
            }
            Value::Template(template) => {
                for part in template.parts.iter() {
                    self.take(size_of_val(part))?;
                    match part {
                        crate::TemplatePart::Text(text) => self.sub(
                            text.len(),
                            "template literal exceeds generated value byte budget",
                        )?,
                        crate::TemplatePart::Hole { value, format, .. } => {
                            self.visit(value, depth - 1)?;
                            if let Some(format) = format {
                                self.visit(format, depth - 1)?;
                            }
                        }
                    }
                }
            }
            Value::Sql(sql) => {
                self.sub(
                    sql.text.len(),
                    "SQL template exceeds generated value byte budget",
                )?;
                self.visit(&sql.parameters, depth - 1)?;
            }
            Value::SqlIdent(name) => {
                self.sub(
                    name.len(),
                    "SQL identifier exceeds generated value byte budget",
                )?;
            }
            Value::String(s) => self.shared_text(s)?,
            Value::Code(document) => {
                self.shared_text(&document.text)?;
                self.sub(
                    size_of_val(document.as_ref())
                        + document.syntax.retained_bytes
                        + document.path.len()
                        + size_of_val(document.scopes.as_ref())
                        + size_of_val(document.highlights.as_ref())
                        + size_of_val(document.diagnostics.as_ref()),
                    "Code document exceeds generated value byte budget",
                )?;
                for scope in document.scopes.iter() {
                    self.sub(
                        scope.id.len() + scope.label.len(),
                        "Code syntax tree exceeds generated value byte budget",
                    )?;
                }
                for highlight in document.highlights.iter() {
                    self.sub(
                        highlight.kind.len(),
                        "Code highlighting exceeds generated value byte budget",
                    )?;
                }
                for issue in document.diagnostics.iter() {
                    self.sub(
                        issue.message.len(),
                        "Code diagnostics exceed generated value byte budget",
                    )?;
                }
                if let crate::code::Content::Patch(patch) = &document.content {
                    for file in &patch.files {
                        self.sub(
                            file.old_path.len() + file.new_path.len(),
                            "Code patch exceeds generated value byte budget",
                        )?;
                        for hunk in &file.hunks {
                            for line in &hunk.lines {
                                let (crate::code::PatchLine::Added(text)
                                | crate::code::PatchLine::Removed(text)
                                | crate::code::PatchLine::Context(text)) = line;
                                self.sub(
                                    text.len() + size_of_val(line),
                                    "Code patch exceeds generated value byte budget",
                                )?;
                            }
                        }
                    }
                }
            }
            Value::Data(value) => self.json(value, depth - 1)?,
            Value::Dict(values) => {
                for (key, value) in values.iter() {
                    self.sub_bytes(key.len())?;
                    self.json(value, depth - 1)?;
                }
            }
            Value::List(_) | Value::Array { .. } => {
                let values = value.list()?;
                self.sub(
                    values.metadata_bytes(),
                    "generated collection metadata byte budget exceeded",
                )?;
                if let Some(cost) = values.budget_cost(depth) {
                    self.sub_bytes(cost.bytes)?;
                    self.sub_items(cost.items, ITEM_ERROR)?;
                    self.budget.observe_depth(depth - cost.depth + 1);
                } else {
                    let (before_bytes, before_items, shared) =
                        (*self.bytes, *self.items, self.budget.shared_visits);
                    let outer_depth = self.budget.minimum_depth.take();
                    let result = values
                        .iter()
                        .try_for_each(|value| self.visit(value, depth - 1));
                    let nested_depth = self.budget.minimum_depth.take();
                    self.budget.minimum_depth = outer_depth;
                    if let Some(nested) = nested_depth {
                        self.budget.observe_depth(nested);
                    }
                    result?;
                    if shared == self.budget.shared_visits {
                        values.remember_budget_cost(Cost {
                            bytes: before_bytes - *self.bytes,
                            items: before_items - *self.items,
                            depth: nested_depth.map_or(1, |minimum| depth - minimum + 1),
                        });
                    }
                }
            }
            Value::Record(values) => {
                for (key, value) in values.iter() {
                    self.sub_bytes(key.len())?;
                    self.visit(value, depth - 1)?;
                }
            }
            Value::Some(value) => self.visit(value, depth - 1)?,
            Value::Variant { fields, .. } => {
                for value in fields.iter() {
                    self.visit(value, depth - 1)?;
                }
            }
            Value::Element(value) => self.element(value, depth - 1)?,
            Value::Animation(value) => self.plan(value, depth - 1)?,
            Value::Predicate(value) => {
                self.element(&value.left, depth - 1)?;
                if let Some(right) = &value.right {
                    self.element(right, depth - 1)?;
                }
            }
            Value::Function { key, ty } => {
                self.sub_bytes(key.len())?;
                crate::type_budget::charge(ty, self.bytes)?;
            }
            Value::Font(font) => match font {
                crate::Font::Asset(values) => self.charge_once(
                    |b| &mut b.assets,
                    values,
                    |c, _| {
                        let size = values
                            .len()
                            .checked_add(FONT_ENTRY_BYTES)
                            .ok_or("shared font byte budget overflow")?;
                        c.sub_bytes(size)
                    },
                )?,
                crate::Font::Family(families) => self.sub_bytes(
                    families
                        .iter()
                        .map(|family| size_of::<String>() + family.len())
                        .sum(),
                )?,
            },
            _ => {}
        }
        Ok(())
    }
}

/// Charge several independently retained roots against one shared payload budget.
/// Reuse the context for a frame or execution prefix; clone it to checkpoint COW state.
pub fn charge_with_budget(
    value: &Value,
    bytes: &mut usize,
    items: &mut usize,
    max_depth: usize,
    fonts: &mut Budget,
) -> Result<(), String> {
    Cursor {
        bytes,
        items,
        budget: fonts,
    }
    .visit(value, max_depth)
}
