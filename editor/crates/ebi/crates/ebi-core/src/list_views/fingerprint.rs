//! Deterministic visual keys retain edit structure instead of flattening every
//! shared snapshot into a repeated copy of the complete item geometry.
use super::*;
use serde::{
    Serializer,
    ser::{SerializeMap, SerializeSeq},
};
use std::{cell::RefCell, collections::BTreeMap, sync::Arc};

type Memo = RefCell<BTreeMap<usize, String>>;

#[derive(Default)]
struct Signatures {
    documents: Memo,
    options: Memo,
    fonts: Memo,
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
    fn font(&self, font: &crate::Font) -> FontKey {
        match font {
            crate::Font::Family(names) => FontKey::Family(names.clone()),
            crate::Font::Asset(bytes) => FontKey::Asset(
                Self::memo(&self.fonts, bytes, || Ok(crate::digest(bytes)))
                    .expect("infallible font digest"),
            ),
        }
    }
    fn document(&self, document: &Arc<crate::code::Document>) -> Result<String, String> {
        Self::memo(&self.documents, document, || {
            crate::digest_json(&document.visual_recipe())
        })
    }
    fn options(&self, options: &Arc<crate::code::view::Options>) -> Result<String, String> {
        Self::memo(&self.options, options, || {
            crate::digest_json(&options.visual_recipe(self.font(&options.font)))
        })
    }
    fn code(
        &self,
        document: &Arc<crate::code::Document>,
        options: &Arc<crate::code::view::Options>,
    ) -> Result<String, String> {
        crate::digest_json(&(self.document(document)?, self.options(options)?))
    }
    fn snapshot(&self, snapshot: &crate::code::view::Snapshot) -> Result<String, String> {
        crate::digest_json(&(
            self.code(&snapshot.document, &snapshot.options)?,
            &snapshot.folded,
            &snapshot.selection,
        ))
    }
}

struct TextKey<'a>(&'a Geometry, &'a Signatures);
impl Serialize for TextKey<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let Geometry::Text {
            text,
            size,
            outline,
            bounds,
            font,
            pending,
            ..
        } = self.0
        else {
            return Err(serde::ser::Error::custom(
                "Text visual key requires Text geometry",
            ));
        };
        // A font recipe can affect later text signals; hash assets once rather than serializing them per glyph.
        (text, size, outline, bounds, pending, self.1.font(font)).serialize(serializer)
    }
}

#[derive(Serialize)]
enum GeometryKey<'a, C> {
    Media(&'a str, &'a Fraction, &'a Fraction, crate::media::Fit),
    Box(&'a crate::CornerRadius, Vec<C>),
    Leaf(&'a Geometry),
    Text(TextKey<'a>),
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
                .map(|child| {
                    if RECURSIVE {
                        ChildKey::Element(ElementKey(child, self.1))
                    } else {
                        ChildKey::Id(child.id.as_str())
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
            } => GeometryKey::Media(asset.fingerprint(), width, height, *fit),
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
            geometry @ Geometry::Text { .. } => GeometryKey::Text(TextKey(geometry, self.1)),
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
    Ok(elements(items)?
        .map(|element| element.id.as_str())
        .collect())
}
fn descriptor(edit: &crate::ListEdit) -> (&'static str, usize, usize, Option<&str>) {
    fn identity(value: &Value) -> Option<&str> {
        match value {
            Value::Element(element) => Some(element.id.as_str()),
            _ => None,
        }
    }
    match edit {
        crate::ListEdit::Append(value) => ("append", 0, 0, identity(value)),
        crate::ListEdit::Insert { index, value } => ("insert", *index, 0, identity(value)),
        crate::ListEdit::RemoveAt(index) => ("remove_at", *index, 0, None),
        crate::ListEdit::ReplaceAt { index, value } => ("replace_at", *index, 0, identity(value)),
        crate::ListEdit::Move {
            from_index,
            to_index,
        } => ("move_item", *from_index, *to_index, None),
    }
}
struct Catalog<'a> {
    lists: &'a ListViews,
    cells: &'a BTreeSet<u64>,
    signatures: &'a Signatures,
}
impl Serialize for Catalog<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        for (id, element) in &self.lists.catalog {
            if self
                .lists
                .owners
                .get(id)
                .is_some_and(|cell| self.cells.contains(cell))
            {
                map.serialize_entry(id, &ElementKey::<false>(element, self.signatures))?;
            }
        }
        map.end()
    }
}
struct Transitions<'a>(&'a Vector<Transition>);
impl Serialize for Transitions<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut sequence = serializer.serialize_seq(Some(self.0.len()))?;
        for event in self.0 {
            let (operation, items) = match &event.operation {
                Some(operation) => (Some(descriptor(operation)), None),
                None => (
                    None,
                    Some(ids(&event.to.items).map_err(serde::ser::Error::custom)?),
                ),
            };
            sequence.serialize_element(&(
                event.start,
                event.end,
                event.easing,
                operation,
                items,
            ))?;
        }
        sequence.end()
    }
}
struct Channels<'a> {
    lists: &'a ListViews,
    cells: &'a BTreeSet<u64>,
}
impl Serialize for Channels<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.cells.len()))?;
        for cell in self.cells {
            let channel =
                self.lists.channels.get(cell).ok_or_else(|| {
                    serde::ser::Error::custom("live view references missing channel")
                })?;
            let initial = ids(&channel.initial.items).map_err(serde::ser::Error::custom)?;
            map.serialize_entry(cell, &(initial, Transitions(&channel.transitions)))?;
        }
        map.end()
    }
}

struct CodeEvents<'a>(&'a Animation, &'a Signatures);
impl Serialize for CodeEvents<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        for (id, state) in &self.0.code_views {
            if self.0.find(id).is_none() || state.events.is_empty() {
                continue;
            }
            let events: Result<Vec<_>, String> = state
                .events
                .values()
                .map(|event| {
                    Ok((
                        event.start,
                        event.end,
                        event.cycle,
                        event.interpolation,
                        event.easing,
                        event.animation,
                        self.1.snapshot(&event.from)?,
                        self.1.snapshot(&event.to)?,
                    ))
                })
                .collect();
            map.serialize_entry(id, &events.map_err(serde::ser::Error::custom)?)?;
        }
        map.end()
    }
}

impl Animation {
    pub fn visual_key(&self) -> Result<Vec<u8>, String> {
        let signatures = Signatures::default();
        let visible = self
            .list_views
            .reachable_views(self.layers.iter().map(|layer| &layer.element));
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
        } = self;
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
                .map(|layer| {
                    (
                        &layer.birth,
                        &layer.cycle,
                        ElementKey::<true>(&layer.element, &signatures),
                    )
                })
                .collect::<Vec<_>>(),
            tracks,
            reactive,
            (
                &views,
                Catalog {
                    lists: list_views,
                    cells: &cells,
                    signatures: &signatures,
                },
                Channels {
                    lists: list_views,
                    cells: &cells,
                },
            ),
            element_index,
            flow_controlled,
            CodeEvents(self, &signatures),
        ))
        .map_err(|error| error.to_string())
    }
}
