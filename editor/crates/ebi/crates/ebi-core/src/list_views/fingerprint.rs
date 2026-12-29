//! Deterministic visual keys retain edit structure instead of flattening every
//! shared snapshot into a repeated copy of the complete item geometry.
use super::*;
use serde::Serializer;
use std::{cell::RefCell, collections::BTreeMap, sync::Arc};

type Memo = RefCell<BTreeMap<usize, String>>;

#[derive(Default)]
struct Signatures {
    documents: Memo,
    options: Memo,
    fonts: Memo,
    outlines: Memo,
}

#[derive(Serialize)]
enum FontKey {
    Asset(String),
    Family(Arc<[String]>),
}

impl Signatures {
    fn memo<T>(
        cache: &Memo,
        value: &Arc<T>,
        compute: impl FnOnce() -> Result<String, String>,
    ) -> Result<String, String> {
        let id = Arc::as_ptr(value) as usize;
        if let Some(hash) = cache.borrow().get(&id) {
            return Ok(hash.clone());
        }
        let hash = compute()?;
        cache.borrow_mut().insert(id, hash.clone());
        Ok(hash)
    }
    fn outline(&self, outline: &Arc<Vec<crate::TextSegment>>) -> String {
        Self::memo(&self.outlines, outline, || {
            Ok(math::outline::fingerprint(outline))
        })
        .expect("infallible outline digest")
    }
    fn font(&self, font: &crate::Font) -> FontKey {
        match font {
            crate::Font::Family(names) => FontKey::Family(names.clone()),
            crate::Font::Asset(bytes) => FontKey::Asset(
                Self::memo(&self.fonts, bytes, || Ok(crate::digest(bytes)))
                    .expect("infallible font digest"),
            ),
        }
    }
    fn code(
        &self,
        document: &Arc<crate::code::Document>,
        options: &Arc<crate::code::view::Options>,
    ) -> Result<String, String> {
        let doc = Self::memo(&self.documents, document, || {
            crate::digest_json(&document.visual_recipe())
        })?;
        let opt = Self::memo(&self.options, options, || {
            crate::digest_json(&options.visual_recipe(self.font(&options.font)))
        })?;
        crate::digest_json(&(doc, opt))
    }
    fn snapshot(&self, s: &crate::code::view::Snapshot) -> Result<String, String> {
        crate::digest_json(&(self.code(&s.document, &s.options)?, &s.folded, &s.selection))
    }
}

#[derive(Serialize)]
enum GeometryKey<'a, C> {
    Media(
        &'a str,
        &'a Fraction,
        &'a Fraction,
        crate::media::Fit,
        Option<&'a crate::media::SvgPart>,
    ),
    Box(&'a crate::CornerRadius, Vec<C>),
    Leaf(&'a Geometry),
    Text(
        &'a str,
        &'a Fraction,
        String,
        &'a crate::verify::Bounds,
        bool,
        FontKey,
    ),
    Outline(String, &'a crate::verify::Bounds),
    Code(Vec<C>, String),
}

/// Source trees/style recipes are preparation metadata. Only the native visual
/// children and normal element properties identify a drawable Code frame.
/// `RECURSIVE = false` serializes child ids (catalog entries); `true` recurses.
struct ElementKey<'a, const RECURSIVE: bool>(&'a Element, &'a Signatures);

#[derive(Serialize)]
#[serde(untagged)]
enum ChildKey<'a> {
    Id(&'a str),
    Element(ElementKey<'a, true>),
}

impl<'a, const RECURSIVE: bool> Serialize for ElementKey<'a, RECURSIVE> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // Exhaustive destructuring makes new visual Element fields a compile
        // error here until they are included in the cache identity.
        let Element {
            id,
            geometry,
            position,
            rotation,
            scale,
            opacity,
            fill,
            stroke,
            reveal,
            horizontal,
            layout,
        } = self.0;
        let map_children = |children: &'a Vector<Element>| -> Vec<ChildKey<'a>> {
            children
                .iter()
                .map(|c| {
                    if RECURSIVE {
                        ChildKey::Element(ElementKey(c, self.1))
                    } else {
                        ChildKey::Id(c.id.as_str())
                    }
                })
                .collect()
        };
        let geometry = match geometry.as_ref() {
            Geometry::Media {
                asset,
                width,
                height,
                fit,
                part,
            } => GeometryKey::Media(asset.fingerprint(), width, height, *fit, part.as_deref()),
            Geometry::Box { children, radius } => GeometryKey::Box(radius, map_children(children)),
            Geometry::Code {
                children,
                document,
                options,
                ..
            } => GeometryKey::Code(
                map_children(children),
                self.1
                    .code(document, options)
                    .map_err(serde::ser::Error::custom)?,
            ),
            Geometry::Text {
                text,
                size,
                outline,
                bounds,
                pending,
                font,
                edit: _,
            } => GeometryKey::Text(
                text,
                size,
                self.1.outline(outline),
                bounds,
                *pending,
                self.1.font(font),
            ),
            Geometry::Outline { outline, bounds } => {
                GeometryKey::Outline(self.1.outline(outline), bounds)
            }
            geometry => GeometryKey::Leaf(geometry),
        };
        (
            id, geometry, position, rotation, scale, opacity, fill, stroke, reveal, horizontal,
            layout,
        )
            .serialize(serializer)
    }
}

fn ids(items: &List) -> Result<Vec<&str>, String> {
    Ok(elements(items)?.map(|e| e.id.as_str()).collect())
}

fn descriptor(edit: &crate::ListEdit) -> (&'static str, usize, usize, Option<&str>) {
    fn id(v: &Value) -> Option<&str> {
        match v {
            Value::Element(e) => Some(e.id.as_str()),
            _ => None,
        }
    }
    match edit {
        crate::ListEdit::Append(v) => ("append", 0, 0, id(v)),
        crate::ListEdit::Insert { index, value } => ("insert", *index, 0, id(value)),
        crate::ListEdit::RemoveAt(index) => ("remove_at", *index, 0, None),
        crate::ListEdit::ReplaceAt { index, value } => ("replace_at", *index, 0, id(value)),
        crate::ListEdit::Move {
            from_index,
            to_index,
        } => ("move_item", *from_index, *to_index, None),
    }
}

fn serialize_catalog<'a>(
    lists: &'a ListViews,
    cells: &'a BTreeSet<u64>,
    signatures: &'a Signatures,
) -> BTreeMap<&'a str, ElementKey<'a, false>> {
    lists
        .catalog
        .iter()
        .filter(|(id, _)| lists.owners.get(*id).is_some_and(|c| cells.contains(c)))
        .map(|(id, el)| (id.as_str(), ElementKey::<false>(el, signatures)))
        .collect()
}

type ChannelKey<'a> = (Vec<&'a str>, Vec<TransitionKey<'a>>);
type TransitionKey<'a> = (
    Fraction,
    Fraction,
    Easing,
    Option<(&'static str, usize, usize, Option<&'a str>)>,
    Option<Vec<&'a str>>,
);
type CodeEventKey = (
    Fraction,
    Fraction,
    Option<math::cycle::Cycle>,
    Option<(Fraction, Fraction)>,
    Easing,
    crate::code::view::PatchAnimation,
    String,
    String,
);

fn serialize_channels<'a>(
    lists: &'a ListViews,
    cells: &'a BTreeSet<u64>,
) -> Result<BTreeMap<u64, ChannelKey<'a>>, String> {
    cells
        .iter()
        .map(|&cell| {
            let ch = lists
                .channels
                .get(&cell)
                .ok_or("live view references missing channel")?;
            let transitions = ch
                .transitions
                .iter()
                .map(|e| {
                    let (op, items) = match &e.operation {
                        Some(op) => (Some(descriptor(op)), None),
                        None => (None, Some(ids(&e.to.items)?)),
                    };
                    Ok((e.start, e.end, e.easing, op, items))
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok((cell, (ids(&ch.initial.items)?, transitions)))
        })
        .collect()
}

fn serialize_code_events<'a>(
    anim: &'a Animation,
    signatures: &'a Signatures,
) -> Result<BTreeMap<&'a str, Vec<CodeEventKey>>, String> {
    anim.code_views
        .iter()
        .filter(|(id, state)| anim.find(id).is_some() && !state.events.is_empty())
        .map(|(id, state)| {
            let events = state
                .events
                .values()
                .map(|e| {
                    Ok((
                        e.start,
                        e.end,
                        e.cycle,
                        e.interpolation,
                        e.easing,
                        e.animation,
                        signatures.snapshot(&e.from)?,
                        signatures.snapshot(&e.to)?,
                    ))
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok((id.as_str(), events))
        })
        .collect()
}

impl Animation {
    pub fn visual_key(&self) -> Result<Vec<u8>, String> {
        let signatures = Signatures::default();
        let visible = self
            .list_views
            .reachable_views(self.layers.iter().map(|l| &l.element));
        let views: BTreeMap<_, _> = visible
            .iter()
            .map(|id| (*id, self.list_views.views[*id]))
            .collect();
        let cells = views.values().copied().collect();
        let Animation {
            dpi,
            width,
            height,
            rate,
            duration,
            indefinite,
            background,
            layers,
            tracks,
            reactive,
            list_views,
            element_index,
            flow_controlled,
            code_views: _,
            audio: _,
        } = self;
        let channels = serialize_channels(list_views, &cells)?;
        let code_events = serialize_code_events(self, &signatures)?;
        crate::math::texture::pixels::with_fingerprint_serialization(|| {
            serde_json::to_vec(&(
                crate::SEMANTICS_VERSION,
                dpi,
                width,
                height,
                rate,
                duration,
                indefinite,
                background,
                layers
                    .iter()
                    .map(|l| {
                        (
                            &l.birth,
                            &l.cycle,
                            ElementKey::<true>(&l.element, &signatures),
                        )
                    })
                    .collect::<Vec<_>>(),
                tracks,
                reactive,
                (
                    &views,
                    serialize_catalog(list_views, &cells, &signatures),
                    channels,
                ),
                element_index,
                flow_controlled,
                code_events,
            ))
        })
        .map_err(|e| e.to_string())
    }
}
