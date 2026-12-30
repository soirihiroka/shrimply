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
            .is_some_and(|e| Arc::ptr_eq(&e, value))
    }
    fn insert(&mut self, value: &Arc<T>) {
        self.0.insert(Self::key(value), Arc::downgrade(value));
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
    samples: [crate::audio::Stereo],
    media: crate::media::Asset,
    icons: crate::media::Icon,
    text: str,
    range_origins: crate::code::view::RangeOrigin,
    type_environments: BTreeMap<String, crate::Type>,
    plans: crate::plan::Animation,
    textures: crate::math::texture::Texture,
    scene_textures: crate::math::scene_texture::SceneTexture,
    models: crate::math::model_3d::Model3D,
    poses: crate::math::model_3d::Pose3D,
    physics: crate::math::model_3d::Physics3D,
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
        let err = "captured type environment exceeds the retained-data budget";
        crate::type_budget::charge_map(types, &mut remaining, err)?;
        sub_budget(
            &mut remaining,
            SharedSet::<BTreeMap<String, crate::Type>>::ENTRY_BYTES
                + size_of::<BTreeMap<String, crate::Type>>()
                + 2 * size_of::<usize>(),
            err,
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
    fn check_depth(&mut self, depth: usize, err: &str) -> Result<(), String> {
        if depth == 0 {
            return Err(err.into());
        }
        self.budget.observe_depth(depth);
        Ok(())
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
            |c, e| c.take(e + size_of::<(usize, usize)>() + text.len()),
        )
    }
    fn charge_scene_texture(
        &mut self,
        scene_tex: &Arc<crate::math::scene_texture::SceneTexture>,
        depth: usize,
    ) -> Result<(), String> {
        self.charge_once(
            |b| &mut b.scene_textures,
            scene_tex,
            |c, extra| {
                c.take(size_of_val(scene_tex.as_ref()).saturating_add(extra))?;
                c.element(&scene_tex.content, depth)
            },
        )
    }

    fn charge_texture(
        &mut self,
        texture: &Arc<crate::math::texture::Texture>,
    ) -> Result<(), String> {
        self.charge_once(
            |b| &mut b.textures,
            texture,
            |c, e| c.take(e + size_of_val(texture.as_ref()) + texture.retained_bytes()),
        )
    }
    fn charge_model_3d(
        &mut self,
        model: &Arc<crate::math::model_3d::Model3D>,
    ) -> Result<(), String> {
        self.charge_once(
            |b| &mut b.models,
            model,
            |c, e| c.take(e + model.retained_bytes()),
        )
    }
    fn charge_pose_3d(&mut self, pose: &Arc<crate::math::model_3d::Pose3D>) -> Result<(), String> {
        self.charge_once(
            |b| &mut b.poses,
            pose,
            |c, e| c.take(e + pose.retained_bytes()),
        )
    }
    fn charge_physics_3d(
        &mut self,
        physics: &Arc<crate::math::model_3d::Physics3D>,
    ) -> Result<(), String> {
        self.charge_once(
            |b| &mut b.physics,
            physics,
            |c, e| c.take(e + physics.retained_bytes()),
        )
    }
    fn charge_paint(&mut self, paint: &crate::Paint, err: &str) -> Result<(), String> {
        if let crate::Paint::LinearGradient { stops, .. } = paint {
            self.sub(size_of_val(stops.as_ref()), err)?;
        }
        Ok(())
    }
    fn json(&mut self, value: &serde_json::Value, depth: usize) -> Result<(), String> {
        self.check_depth(depth, "generated value nesting limit exceeded")?;
        self.take(size_of_val(value))?;
        match value {
            serde_json::Value::String(s) => self.sub_bytes(s.len())?,
            serde_json::Value::Array(vs) => vs.iter().try_for_each(|v| self.json(v, depth - 1))?,
            serde_json::Value::Object(vs) => vs.iter().try_for_each(|(k, v)| {
                self.sub_bytes(k.len())?;
                self.json(v, depth - 1)
            })?,
            _ => {}
        }
        Ok(())
    }
    fn plan(&mut self, value: &Arc<crate::plan::Animation>, depth: usize) -> Result<(), String> {
        self.check_depth(depth, "animation plan nesting limit exceeded")?;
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
                    Node::Element(el) => c.visit(&Value::Element(el.clone()), depth - 1)?,
                    Node::Container(children)
                    | Node::Scope { children, .. }
                    | Node::Effect { children, .. } => {
                        if let Node::Scope { elements, .. } = value.node.as_ref() {
                            for el in elements {
                                c.visit(&Value::Element(el.clone()), depth - 1)?;
                            }
                        }
                        if let Node::Effect { effect, .. } = value.node.as_ref() {
                            c.shared_text(&effect.operation)?;
                            for (k, arg) in &effect.arguments {
                                c.take(k.len())?;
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
                    Node::Sound { voice, .. } => {
                        c.sub_bytes(size_of_val(voice.as_ref()))?;
                        c.sub_bytes(size_of_val(voice.effects.as_ref()))?;
                        c.sub_bytes(size_of_val(voice.route.as_ref()))?;
                        for bus in &voice.route {
                            c.sub_bytes(
                                bus.name.len()
                                    + bus.output.len()
                                    + bus.aux.len()
                                    + bus.sidechain.len()
                                    + size_of_val(bus.effects.as_ref()),
                            )?;
                        }
                        for fx in voice
                            .effects
                            .iter()
                            .chain(voice.route.iter().flat_map(|b| b.effects.iter()))
                        {
                            if let crate::audio::Effect::Convolution {
                                revision, impulse, ..
                            } = fx
                            {
                                c.shared_text(revision)?;
                                c.charge_once(
                                    |b| &mut b.samples,
                                    impulse,
                                    |c, e| c.sub_bytes(e + size_of_val(impulse.as_ref())),
                                )?;
                            }
                            if let crate::audio::Effect::Bank { modes, .. } = fx {
                                c.sub_bytes(size_of_val(modes.as_ref()))?;
                            }
                        }
                        for lane in voice.controls() {
                            c.sub_bytes(size_of_val(lane.as_ref()))?;
                        }
                        match &voice.source {
                            crate::audio::Source::Sample {
                                frames, revision, ..
                            } => {
                                c.shared_text(revision)?;
                                c.charge_once(
                                    |b| &mut b.samples,
                                    frames,
                                    |c, e| c.sub_bytes(e + size_of_val(frames.as_ref())),
                                )?;
                            }
                            crate::audio::Source::Tables { cycles, .. } => {
                                c.sub_bytes(size_of_val(cycles.as_ref()))?;
                                for table in cycles.iter() {
                                    c.sub_bytes(size_of_val(table.as_ref()))?;
                                }
                            }
                            crate::audio::Source::Physical(m) => {
                                c.sub_bytes(
                                    size_of_val(m.params.as_ref()) + size_of_val(m.holes.as_ref()),
                                )?;
                            }
                            crate::audio::Source::Harmonics(h) => {
                                c.sub_bytes(size_of_val(h.as_ref()))?
                            }
                            _ => {}
                        }
                    }
                    Node::Hold(_) | Node::WaitUntil(_) | Node::Page => {}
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
        self.take(options.metadata_bytes())
    }
    fn element(&mut self, value: &Element, depth: usize) -> Result<(), String> {
        self.check_depth(depth, "generated element nesting limit exceeded")?;
        self.take(size_of_val(value) + value.id.len())?;
        if let Some(m) = value.layout.material.as_deref() {
            self.take(size_of_val(m))?;
            if let crate::Material::Shader { source, .. } = m {
                self.shared_text(source)?;
            }
        }
        if let Some(trace) = value.layout.trace.as_deref() {
            self.take(size_of_val(trace) + trace.target.len())?;
        }
        if let Some(r) = value.layout.ripple.as_deref() {
            self.take(size_of_val(r))?;
        }
        if let Some(f) = &value.layout.spatial_face {
            self.take(size_of_val(f.positions.as_slice()) + size_of_val(f.normals.as_slice()))?;
        }
        for p in [&value.layout.spatial_path, &value.layout.spatial_pressure]
            .into_iter()
            .flatten()
        {
            self.take(size_of_val(p.as_slice()))?;
        }
        if let Some(p) = &value.layout.plot {
            self.take(p.source_bytes())?;
            if let crate::math::projection::Plot::Scene(scene) = p.as_ref() {
                for st in scene.scene_textures() {
                    self.charge_scene_texture(st, depth - 1)?;
                }
                for ms in scene.model_series() {
                    let inst = ms.instance;
                    self.charge_model_3d(&inst.model)?;
                    if let Some(pose) = &inst.pose {
                        self.charge_pose_3d(pose)?;
                    }
                }
            }
        }
        if let Some(f) = &value.layout.latex {
            self.take(size_of_val(f.as_ref()))?;
            self.shared_text(&f.source)?;
            if let Some(matches) = &f.matches {
                self.take(matches.bytes())?;
            }
        }
        if !value.layout.text.cursors.is_empty() {
            self.take(size_of_val(value.layout.text.cursors.as_ref()))?;
        }
        for cursor in value.layout.text.cursor_elements.iter() {
            self.element(cursor, depth - 1)?;
        }
        self.charge_paint(
            &value.fill,
            "gradient paint exceeds generated value byte budget",
        )?;
        if let Some(stroke) = &value.stroke {
            self.charge_paint(
                &stroke.paint,
                "gradient border exceeds generated value byte budget",
            )?;
        }
        match value.geometry.as_ref() {
            Geometry::Media { asset, part, .. } => {
                if let Some(part) = part {
                    self.take(size_of_val(part.as_ref()) + size_of_val(&*part.path))?;
                }
                self.charge_once(
                    |b| &mut b.media,
                    asset,
                    |c, entry| {
                        c.take(entry + size_of_val(asset.as_ref()) + asset.fingerprint().len())?;
                        match asset.source() {
                            crate::media::Source::Encoded(data) => c.take(data.len()),
                            crate::media::Source::Icon(icon) => c.charge_once(
                                |b| &mut b.icons,
                                icon,
                                |c, e| c.take(e + icon.retained_bytes()),
                            ),
                            crate::media::Source::Texture(t) => c.charge_texture(t),
                            crate::media::Source::Shader(s) => {
                                c.take(size_of_val(s.as_ref()) + s.kernel.bytes())
                            }
                            crate::media::Source::Kernel(k) => c.take(k.bytes()),
                            crate::media::Source::Video(v) => {
                                c.take(size_of_val(v) + v.revision.len())
                            }
                            crate::media::Source::Inochi2D(p) => c.take(
                                p.bytes.len()
                                    + std::mem::size_of_val(&*p.keys)
                                    + std::mem::size_of_val(&*p.switches)
                                    + p.keys.iter().map(|k| k.name.len()).sum::<usize>()
                                    + p.switches.iter().map(|s| s.node.len()).sum::<usize>(),
                            ),
                            crate::media::Source::Asciinema(ac) => {
                                c.take(size_of_val(ac.as_ref()) + ac.bytes.len())
                            }
                        }
                    },
                )?
            }
            Geometry::Box { children, .. } => children
                .iter()
                .try_for_each(|c| self.element(c, depth - 1))?,
            Geometry::Code {
                document,
                options,
                presentation,
                children,
                ..
            } => {
                self.visit(&Value::Code(document.clone()), depth - 1)?;
                self.code_options(options, depth - 1)?;
                if let Some(pres) = presentation {
                    let mut prev: Option<&crate::code::view::Snapshot> = None;
                    for snap in [&pres.from, &pres.to] {
                        if !Arc::ptr_eq(document, &snap.document)
                            && prev.is_none_or(|o| !Arc::ptr_eq(&o.document, &snap.document))
                        {
                            self.visit(&Value::Code(snap.document.clone()), depth - 1)?;
                        }
                        if !Arc::ptr_eq(options, &snap.options)
                            && prev.is_none_or(|o| !Arc::ptr_eq(&o.options, &snap.options))
                        {
                            self.code_options(&snap.options, depth - 1)?;
                        }
                        for r in snap.selection.iter() {
                            self.code_range(r)?;
                        }
                        self.take(
                            size_of_val(snap.as_ref())
                                + snap
                                    .folded
                                    .iter()
                                    .map(|id| size_of_val(id) + id.len())
                                    .sum::<usize>()
                                + size_of_val(snap.selection.as_ref()),
                        )?;
                        prev = Some(snap.as_ref());
                    }
                    self.take(size_of_val(pres))?;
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
                self.sub_bytes(size_of_val(points.as_slice()))?
            }
            _ => {}
        }
        Ok(())
    }
    fn visit(&mut self, value: &Value, depth: usize) -> Result<(), String> {
        take_value(value, self.bytes, self.items, depth)?;
        self.budget.observe_depth(depth);
        match value {
            Value::Texture(t) => self.charge_texture(t)?,
            Value::SceneTexture(s) => self.charge_scene_texture(s, depth - 1)?,
            Value::Model3D(m) => self.charge_model_3d(m)?,
            Value::Pose3D(p) => self.charge_pose_3d(p)?,
            Value::Physics3D(w) => self.charge_physics_3d(w)?,
            Value::Shader(k) => self.take(k.bytes())?,
            Value::Curve(c) => self.charge_once(
                |b| &mut b.curves,
                c,
                |cur, e| cur.take(e + c.resident_bytes()),
            )?,
            Value::DataFrame(f) => {
                self.sub(
                    f.retained_bytes,
                    "DataFrame plan metadata exceeds generated value byte budget",
                )?;
                self.sub_items(
                    f.retained_items,
                    "DataFrame retained input exceeds generated value item budget",
                )?;
            }
            Value::Series(s) => {
                self.sub(
                    s.frame.retained_bytes.saturating_add(s.expression_bytes),
                    "Series expression and retained input exceed generated value byte budget",
                )?;
                self.sub_items(
                    s.frame.retained_items.saturating_add(s.nodes),
                    "Series expression and retained input exceed generated value item budget",
                )?;
            }
            Value::Template(t) => {
                for part in t.parts.iter() {
                    self.take(size_of_val(part))?;
                    match part {
                        crate::TemplatePart::Text(text) => self.sub(
                            text.len(),
                            "template literal exceeds generated value byte budget",
                        )?,
                        crate::TemplatePart::Hole { value, format, .. } => {
                            self.visit(value, depth - 1)?;
                            if let Some(fmt) = format {
                                self.visit(fmt, depth - 1)?;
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
            Value::SqlIdent(name) => self.sub(
                name.len(),
                "SQL identifier exceeds generated value byte budget",
            )?,
            Value::String(s) => self.shared_text(s)?,
            Value::Code(doc) => {
                self.shared_text(&doc.text)?;
                self.sub(
                    size_of_val(doc.as_ref())
                        + doc.syntax.retained_bytes
                        + doc.path.len()
                        + size_of_val(doc.scopes.as_ref())
                        + size_of_val(doc.highlights.as_ref())
                        + size_of_val(doc.diagnostics.as_ref()),
                    "Code document exceeds generated value byte budget",
                )?;
                self.sub(
                    doc.scopes.iter().fold(0usize, |acc, s| {
                        acc.saturating_add(s.id.len().saturating_add(s.label.len()))
                    }),
                    "Code syntax tree exceeds generated value byte budget",
                )?;
                self.sub(
                    doc.highlights
                        .iter()
                        .fold(0usize, |acc, h| acc.saturating_add(h.kind.len())),
                    "Code highlighting exceeds generated value byte budget",
                )?;
                self.sub(
                    doc.diagnostics
                        .iter()
                        .fold(0usize, |acc, d| acc.saturating_add(d.message.len())),
                    "Code diagnostics exceed generated value byte budget",
                )?;
                if let crate::code::Content::Patch(patch) = &doc.content {
                    for file in &patch.files {
                        self.sub(
                            file.old_path.len() + file.new_path.len(),
                            "Code patch exceeds generated value byte budget",
                        )?;
                        for line in file.hunks.iter().flat_map(|h| &h.lines) {
                            let (crate::code::PatchLine::Added(t)
                            | crate::code::PatchLine::Removed(t)
                            | crate::code::PatchLine::Context(t)) = line;
                            self.sub(
                                t.len() + size_of_val(line),
                                "Code patch exceeds generated value byte budget",
                            )?;
                        }
                    }
                }
            }
            Value::Data(v) => self.json(v, depth - 1)?,
            Value::Dict(vs) => vs.iter().try_for_each(|(k, v)| {
                self.sub_bytes(k.len())?;
                self.json(v, depth - 1)
            })?,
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
                    let result = values.iter().try_for_each(|v| self.visit(v, depth - 1));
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
                            depth: nested_depth.map_or(1, |m| depth - m + 1),
                        });
                    }
                }
            }
            Value::Record(vs) => vs.iter().try_for_each(|(k, v)| {
                self.sub_bytes(k.len())?;
                self.visit(v, depth - 1)
            })?,
            Value::Some(v) => self.visit(v, depth - 1)?,
            Value::Variant { fields, .. } => {
                fields.iter().try_for_each(|v| self.visit(v, depth - 1))?
            }
            Value::Element(v) => self.element(v, depth - 1)?,
            Value::Animation(v) => self.plan(v, depth - 1)?,
            Value::Predicate(v) => {
                self.element(&v.left, depth - 1)?;
                if let Some(right) = &v.right {
                    self.element(right, depth - 1)?;
                }
            }
            Value::Function { key, ty } => {
                self.sub_bytes(key.len())?;
                crate::type_budget::charge(ty, self.bytes)?;
            }
            Value::Font(font) => match font {
                crate::Font::Asset(vs) => self.charge_once(
                    |b| &mut b.assets,
                    vs,
                    |c, _| {
                        c.sub_bytes(
                            vs.len()
                                .checked_add(FONT_ENTRY_BYTES)
                                .ok_or("shared font byte budget overflow")?,
                        )
                    },
                )?,
                crate::Font::Family(fs) => {
                    self.sub_bytes(fs.iter().map(|f| size_of::<String>() + f.len()).sum())?
                }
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

pub fn charge_element_with_budget(
    element: &Element,
    bytes: &mut usize,
    items: &mut usize,
    max_depth: usize,
    fonts: &mut Budget,
) -> Result<(), String> {
    let mut cursor = Cursor {
        bytes,
        items,
        budget: fonts,
    };
    cursor.check_depth(max_depth, "generated value nesting limit exceeded")?;
    cursor.take(size_of::<Value>())?;
    cursor.element(element, max_depth - 1)
}

/// Measure `(bytes, items)` consumed by one value at `max_depth`.
pub fn measure(value: &Value, max_depth: usize) -> Result<(usize, usize), String> {
    let (mut rem_bytes, mut rem_items) = (usize::MAX, usize::MAX);
    charge(value, &mut rem_bytes, &mut rem_items, max_depth)?;
    Ok((usize::MAX - rem_bytes, usize::MAX - rem_items))
}

/// Compute total retained bytes for a collection of elements/values plus fixed overhead,
/// failing with `overflow_error` on arithmetic or budget overflow.
pub fn retained_bytes<'a, 'b>(
    elements: impl IntoIterator<Item = &'a Element>,
    values: impl IntoIterator<Item = &'b Value>,
    extra: usize,
    max_bytes: usize,
    max_depth: usize,
    overflow_error: &str,
) -> Result<usize, String> {
    let mut remaining = max_bytes.checked_sub(extra).ok_or(overflow_error)?;
    let (mut items, mut budget) = (usize::MAX, Budget::default());
    let mut cursor = Cursor {
        bytes: &mut remaining,
        items: &mut items,
        budget: &mut budget,
    };
    for element in elements {
        cursor
            .check_depth(max_depth, "generated value nesting limit exceeded")
            .and_then(|()| cursor.take(size_of::<Value>()))
            .and_then(|()| cursor.element(element, max_depth - 1))
            .map_err(|_| overflow_error.to_owned())?;
    }
    for value in values {
        cursor
            .visit(value, max_depth)
            .map_err(|_| overflow_error.to_owned())?;
    }
    Ok(max_bytes - remaining)
}
