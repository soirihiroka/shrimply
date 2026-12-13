//! Resolve changed code descriptors; timeline sampling never interprets Ebi source.
use super::{MAX_CACHE_BYTES, length_f64, prepare_with_cursors, retained_bytes, transition};
use crate::font::portable::FontKey;
use ebi_core::{
    Element, Fraction, Geometry, Value,
    cache::SharedCache,
    code::{
        Document,
        view::{Options, PatchAnimation, Snapshot, Token},
    },
    digest_json, math,
};
use serde::Serialize;
use std::sync::{Arc, Weak};

const MAX_LAYOUT_ENTRIES: usize = 256;
const MAX_LAYOUT_HINT_BYTES: usize = 256 * 1024;

struct Endpoint {
    // Retains every Arc payload used by the layout cache identity, including pre-parse annotations.
    _source: Arc<Document>,
    document: Arc<Document>,
    options: Arc<Options>,
    tokens: imbl::Vector<Token>,
    cursors: imbl::Vector<Element>,
    size: [f64; 2],
    rows: Vec<super::SourceRow>,
}

type Identity = (
    String,
    usize,
    Option<crate::font::FontEpoch>,
    ebi_core::text::Recipe,
);
struct Hint {
    snapshot: Weak<Snapshot>,
    key: String,
}
enum Artifact {
    Endpoint(Arc<Endpoint>),
    Flow(Arc<super::Flow>),
}
static CONTENT: SharedCache<String, Artifact> =
    SharedCache::new(MAX_CACHE_BYTES, MAX_LAYOUT_ENTRIES);
static IDENTITIES: SharedCache<Identity, Hint> =
    SharedCache::new(MAX_LAYOUT_HINT_BYTES, MAX_LAYOUT_ENTRIES);

pub(super) fn flow(
    key: &str,
    value: Option<super::Flow>,
) -> Result<Option<Arc<super::Flow>>, String> {
    let key = key.to_owned();
    if let Some(artifact) = CONTENT.get(&key)
        && let Artifact::Flow(flow) = artifact.as_ref()
    {
        return Ok(Some(flow.clone()));
    }
    let Some(value) = value else {
        return Ok(None);
    };
    let bytes = value.retained_bytes(key.len() + std::mem::size_of::<Artifact>())?;
    let flow = Arc::new(value);
    CONTENT
        .lock()
        .insert(key, Arc::new(Artifact::Flow(flow.clone())), bytes);
    Ok(Some(flow))
}

// Native-only identity: each cached artifact retains these immutable payloads,
// so addresses cannot be recycled while a matching cache entry is alive.
pub(super) fn document_identity(document: &Document) -> impl Serialize {
    (
        document.language,
        Arc::as_ptr(&document.text) as *const () as usize,
        document.text.len(),
        document.syntax_parsed,
        Arc::as_ptr(&document.highlights) as *const () as usize,
        document.highlights.len(),
        Arc::as_ptr(&document.scopes) as *const () as usize,
        document.scopes.len(),
    )
}

fn plain_snapshot(document: &Arc<Document>, options: &Arc<Options>) -> Arc<Snapshot> {
    Arc::new(Snapshot {
        document: document.clone(),
        options: options.clone(),
        folded: imbl::OrdSet::new(),
        selection: Arc::from([]),
    })
}

fn endpoint(
    id: &str,
    snapshot: &Arc<Snapshot>,
    recipe: ebi_core::text::Recipe,
    cursors: &[ebi_core::text::Cursor],
) -> Result<Arc<Endpoint>, String> {
    let epoch = crate::font::system_font_epoch();
    let layout_id = if cursors.is_empty() {
        id.to_owned()
    } else {
        format!("{id}/{}", digest_json(&cursors)?)
    };
    let identity = (layout_id, Arc::as_ptr(snapshot) as usize, epoch, recipe);
    if let Some(hint) = IDENTITIES.get(&identity)
        && hint
            .snapshot
            .upgrade()
            .is_some_and(|root| Arc::ptr_eq(&root, snapshot))
        && let Some(artifact) = CONTENT.get(&hint.key)
        && let Artifact::Endpoint(endpoint) = artifact.as_ref()
    {
        return Ok(endpoint.clone());
    }
    let options = &snapshot.options;
    let key = digest_json(&(
        &identity.0,
        document_identity(&snapshot.document),
        &snapshot.document.path,
        options.visual_recipe(FontKey::of(&options.font)),
        recipe,
        epoch,
        &snapshot.folded,
        &snapshot.selection,
    ))?;
    let hint = Arc::new(Hint {
        snapshot: Arc::downgrade(snapshot),
        key: key.clone(),
    });
    let hint_bytes =
        std::mem::size_of::<Hint>() + std::mem::size_of::<Identity>() + 2 * id.len() + key.len();
    if let Some(artifact) = CONTENT.get(&key)
        && let Artifact::Endpoint(endpoint) = artifact.as_ref()
    {
        IDENTITIES.lock().insert(identity, hint, hint_bytes);
        return Ok(endpoint.clone());
    }
    let document = Arc::new(crate::code::parse(snapshot.document.as_ref().clone())?);
    let prepared = prepare_with_cursors(
        id,
        &document,
        options,
        &snapshot.folded,
        &snapshot.selection,
        recipe,
        cursors,
    )?;
    let tokens = prepared.tokens;
    let extra_values = prepared
        .cursors
        .iter()
        .cloned()
        .map(|cursor| Value::Element(Arc::new(cursor)))
        .chain([
            Value::Code(document.clone()),
            Value::Code(snapshot.document.clone()),
            Value::Font(options.font.clone()),
        ]);
    let extra_bytes = std::mem::size_of::<Endpoint>()
        + std::mem::size_of::<Artifact>()
        + prepared.rows.capacity() * std::mem::size_of::<super::SourceRow>()
        + key.len()
        + options.spans.len() * std::mem::size_of::<ebi_core::code::view::Override>()
        + options
            .theme
            .styles
            .iter()
            .map(|(name, style)| name.len() + std::mem::size_of_val(style))
            .sum::<usize>();
    let bytes = retained_bytes(
        tokens.iter(),
        extra_values,
        prepared.rows.len(),
        extra_bytes,
        "code layout",
    )?;
    let endpoint = Arc::new(Endpoint {
        _source: snapshot.document.clone(),
        document,
        options: options.clone(),
        tokens,
        cursors: prepared.cursors,
        size: prepared.size,
        rows: prepared.rows,
    });
    CONTENT
        .lock()
        .insert(key, Arc::new(Artifact::Endpoint(endpoint.clone())), bytes);
    IDENTITIES.lock().insert(identity, hint, hint_bytes);
    Ok(endpoint)
}

/// Source selections use the exact native visual rows already retained for rendering.
pub fn range_bounds(
    element: &Element,
    selected: &ebi_core::code::view::Range,
) -> Result<[f64; 2], String> {
    let Geometry::Code {
        document,
        options,
        presentation,
        ..
    } = element.geometry.as_ref()
    else {
        return Err("source range scrolling requires Code".into());
    };
    let snapshot = presentation.as_ref().map_or_else(
        || plain_snapshot(document, options),
        |event| event.to.clone(),
    );
    let recipe = element
        .layout
        .text
        .resolved
        .ok_or("source range scrolling requires resolved Code layout")?;
    let endpoint = endpoint(&element.id, &snapshot, recipe, &[])?;
    let selected_bytes = ebi_core::code::view::resolve_ranges(
        &element.id,
        &endpoint.document,
        std::slice::from_ref(selected),
    )?
    .pop()
    .expect("one requested source range");
    let folded: Vec<_> = endpoint
        .document
        .scopes
        .iter()
        .filter(|scope| snapshot.folded.contains(&scope.id))
        .map(|scope| {
            Ok((
                scope.start_line,
                scope.hidden_end_line(&endpoint.document.text)?,
            ))
        })
        .collect::<Result<_, String>>()?;
    let visible = |position: (usize, usize), end: bool| {
        folded
            .iter()
            .filter(|(start, last)| *start < position.0 && position.0 <= *last)
            .min_by_key(|(start, _)| *start)
            .map_or(position, |(start, _)| (start + usize::from(end), 1))
    };
    let start = visible((selected.start_line, selected.start_column), false);
    let end = visible((selected.end_line, selected.end_column), true);
    let mut matching = endpoint.rows.iter().filter(|row| {
        if start == end {
            row.start <= start && start < row.end || row.start == row.end && start == row.start
        } else {
            row.start < end && start < row.end
                || row.start == row.end && start <= row.start && row.start < end
        }
    });
    let padding = math::to_f64(element.layout.padding)?;
    if let Some(first) = matching.next() {
        return Ok(matching
            .fold([first.top, first.bottom], |bounds, row| {
                [bounds[0].min(row.top), bounds[1].max(row.bottom)]
            })
            .map(|position| position + padding));
    }
    if selected_bytes.is_empty() && selected_bytes.start == endpoint.document.text.len() {
        return Ok(endpoint
            .rows
            .last()
            .map_or([0., endpoint.size[1]], |row| [row.top, row.bottom])
            .map(|position| position + padding));
    }
    Err("selected source range has no visible native layout row".into())
}

fn fold_clip<'a>(
    id: &'a str,
    from: &Snapshot,
    to: &Snapshot,
    old: &Endpoint,
    new: &Endpoint,
    progress: Fraction,
) -> Result<Option<transition::FoldClip<'a>>, String> {
    let opening = from.folded.len() > to.folded.len();
    let (open, closed, layout) = if opening {
        (to, from, new)
    } else {
        (from, to, old)
    };
    let Some(scope_id) = closed
        .folded
        .iter()
        .find(|scope| !open.folded.contains(*scope))
    else {
        return Ok(None);
    };
    let Some(scope) = layout
        .document
        .scopes
        .iter()
        .find(|scope| &scope.id == scope_id)
    else {
        return Ok(None);
    };
    let first = scope.start_line + 1;
    let last = scope.hidden_end_line(&layout.document.text)?;
    let start = layout.rows.partition_point(|row| row.start.0 < first);
    let end = layout.rows.partition_point(|row| row.start.0 <= last);
    if start >= end {
        return Ok(None);
    }
    let top = layout.rows[start].top;
    let full = layout.rows[end - 1].bottom - top;
    let height = if opening {
        math::float_lerp(0., full, progress)?
    } else {
        math::float_lerp(full, 0., progress)?
    };
    Ok(Some(transition::FoldClip {
        id,
        lines: first..=last,
        top,
        width: layout.size[0],
        height,
    }))
}

pub fn resolve_pending(element: &mut Element, _time: Fraction) -> Result<(), String> {
    let Geometry::Code {
        document,
        options,
        presentation,
        ..
    } = element.geometry.as_ref()
    else {
        return Ok(());
    };
    let recipe = element.layout.text.recipe(true);
    if !crate::requires_resolution(element) {
        return Ok(());
    }
    let (from, to, progress, appearance, raw_progress, animation) =
        if let Some(presentation) = presentation {
            (
                presentation.from.clone(),
                presentation.to.clone(),
                presentation.progress,
                presentation.appearance,
                presentation.raw_progress,
                presentation.animation,
            )
        } else {
            let snapshot = plain_snapshot(document, options);
            (
                snapshot.clone(),
                snapshot,
                1.into(),
                1.into(),
                1.into(),
                PatchAnimation::Morph,
            )
        };
    let (resolved, mut children, mut size) = if raw_progress == 0.into() || raw_progress == 1.into()
    {
        let snapshot = if raw_progress == 0.into() { &from } else { &to };
        let resolved = endpoint(&element.id, snapshot, recipe, &element.layout.text.cursors)?;
        let children = resolved.tokens.iter().map(transition::at).collect();
        let size = resolved.size;
        (resolved, children, size)
    } else {
        let old = endpoint(&element.id, &from, recipe, &[])?;
        let new = endpoint(&element.id, &to, recipe, &element.layout.text.cursors)?;
        let (progress, fold) = if animation == PatchAnimation::Collapse {
            // Whitespace that joins logical lines has no separate body viewport.
            let fold = if recipe.white_space.preserves_newlines() {
                fold_clip(&element.id, &from, &to, &old, &new, appearance)?
            } else {
                None
            };
            (appearance, fold)
        } else {
            (progress, None)
        };
        let children = transition::sample(
            &old.tokens,
            &new.tokens,
            progress,
            appearance,
            raw_progress,
            animation,
            fold,
        )?;
        let size = [
            math::motion_lerp(old.size[0], new.size[0], progress, true)?.max(0.),
            math::motion_lerp(old.size[1], new.size[1], progress, true)?.max(0.),
        ];
        (new, children, size)
    };
    if animation == PatchAnimation::Typewriter
        && raw_progress > 0.into()
        && raw_progress < 1.into()
        && (element.layout.width.is_none() || element.layout.height.is_none())
    {
        // A wide early grapheme can exceed a proportional box-size interpolation.
        for child in children.iter().filter(|child| {
            matches!(
                child.geometry.as_ref(),
                Geometry::Text { .. } | Geometry::Box { .. }
            )
        }) {
            let bounds = ebi_core::verify::bounds(child)?;
            for (axis, dimension) in size.iter_mut().enumerate() {
                *dimension = dimension.max(bounds.max.values[axis]);
            }
        }
    }
    children.append(resolved.cursors.clone());
    let padding = 2. * math::to_f64(element.layout.padding)?;
    for (target, size) in [
        (&mut element.layout.width, size[0]),
        (&mut element.layout.height, size[1]),
    ] {
        if target.is_none() {
            *target = Some(length_f64(size + padding)?);
        }
    }
    let Geometry::Code {
        document,
        options,
        children: current,
        pending,
        source_changed,
        ..
    } = Arc::make_mut(&mut element.geometry)
    else {
        unreachable!("pending Code descriptor")
    };
    *document = resolved.document.clone();
    *options = resolved.options.clone();
    *current = children;
    *pending = false;
    *source_changed = false;
    element.layout.text.resolved = Some(recipe);
    Ok(())
}
