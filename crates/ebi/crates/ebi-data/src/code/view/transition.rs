//! One transition engine for every code view, including signal-controlled styles.
mod correspondence;
mod fragments;
use ebi_core::{
    Element, Fraction, Geometry, List, Number, Type, Unit, Value,
    cache::Cache,
    code::view::{PatchAnimation, Style, Token},
    math,
};
use imbl::Vector;
use std::sync::{Arc, Mutex, OnceLock};
use unicode_segmentation::UnicodeSegmentation;

const MAX_TRANSITION_BYTES: usize = 64 * 1024 * 1024;
const MAX_TRANSITION_ENTRIES: usize = 128;
const MAX_TRANSITION_ITEMS: usize = 1_000_000;
const MAX_TRANSITION_DEPTH: usize = 256;
const PARAGRAPH: &str = "paragraph";

pub(super) struct FoldClip<'a> {
    pub id: &'a str,
    pub lines: std::ops::RangeInclusive<usize>,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl FoldClip<'_> {
    fn clip(self, mut children: Vector<Element>) -> Result<Element, String> {
        for child in &mut children {
            child.position.values[1] -= self.top;
        }
        let mut viewport = super::element(
            format!("{}/@fold-body", self.id),
            Arc::new(Geometry::Box {
                children,
                radius: Default::default(),
            }),
            [0., self.top],
            ebi_core::Color::from([0.into(); 4]),
            1.into(),
        );
        for (dimension, size) in [
            (&mut viewport.layout.width, self.width),
            (&mut viewport.layout.height, self.height),
        ] {
            *dimension = Some(Number {
                value: math::from_f64(size)?,
                unit: Unit::Length,
            });
        }
        viewport.layout.overflow_y = ebi_core::Overflow::Hidden;
        Ok(viewport)
    }
}

struct Incoming {
    previous: Option<usize>,
    boundaries: Arc<[usize]>,
    before: usize,
}
struct Outgoing {
    index: usize,
    boundaries: Arc<[usize]>,
    before: usize,
}
struct Plan {
    source: Vector<Token>,
    target: Vector<Token>,
    from: Vector<Token>,
    to: Vector<Token>,
    incoming: Vec<Incoming>,
    outgoing: Vec<Outgoing>,
    characters: usize,
    deletion_characters: usize,
}

fn native_text(element: &Element) -> Option<(&str, &ebi_core::Font)> {
    if let Geometry::Text { text, font, .. } = element.geometry.as_ref() {
        return Some((text, font));
    }
    element.geometry.children()?.iter().find_map(native_text)
}

fn text(element: &Element) -> Option<&str> {
    native_text(element).map(|(text, _)| text)
}

fn boundaries(text: &str) -> Arc<[usize]> {
    text.grapheme_indices(true)
        .map(|(offset, grapheme)| offset + grapheme.len())
        .collect()
}

fn common_graphemes(a: &str, b: &str) -> usize {
    a.graphemes(true)
        .zip(b.graphemes(true))
        .take_while(|(a, b)| a == b)
        .count()
}

fn typing_steps(progress: Fraction, characters: usize) -> Result<usize, String> {
    math::functions::evaluate(
        "floor",
        &[Number {
            value: progress * Fraction::from(characters as u64),
            unit: Unit::Number,
        }],
    )?
    .usize()
}

fn plan(
    source: &Vector<Token>,
    target: &Vector<Token>,
    animation: PatchAnimation,
) -> Result<Arc<Plan>, String> {
    type Key = (usize, usize, u8);
    static CACHE: OnceLock<Mutex<Cache<Key, Plan>>> = OnceLock::new();
    let key = (
        std::ptr::from_ref(source) as usize,
        std::ptr::from_ref(target) as usize,
        animation as u8,
    );
    let cache =
        CACHE.get_or_init(|| Mutex::new(Cache::new(MAX_TRANSITION_BYTES, MAX_TRANSITION_ENTRIES)));
    if let Some(plan) = cache
        .lock()
        .expect("code transition cache poisoned")
        .get(&key)
        && plan.source.ptr_eq(source)
        && plan.target.ptr_eq(target)
    {
        return Ok(plan);
    }
    let typing = animation == PatchAnimation::Typewriter;
    let (from, to, matches) = if animation != PatchAnimation::Fade {
        fragments::prepare(source, target, typing)?
    } else {
        (
            source.clone(),
            target.clone(),
            correspondence::matches(source, target, false),
        )
    };
    let mut retained = vec![false; from.len()];
    let mut incoming = Vec::with_capacity(to.len());
    let mut characters = 0usize;
    let mut last_typed: Option<(usize, usize)> = None;
    for (token, previous) in to.iter().zip(matches) {
        if let Some(index) = previous {
            retained[index] = true;
        }
        let mut ends: Arc<[usize]> = Arc::from([]);
        if typing && !token.is_gutter() {
            if previous.is_some() {
                last_typed = None;
            } else if let Some(word) = text(&token.element) {
                if let Some((line, column)) = last_typed {
                    let gap = if line == token.line {
                        token.column.saturating_sub(column)
                    } else {
                        token.column
                    };
                    characters = characters
                        .checked_add(gap)
                        .ok_or("typewriter character count overflow")?;
                }
                ends = boundaries(word);
                last_typed = Some((token.line, token.column + word.chars().count()));
            }
        }
        let before = characters;
        characters = characters
            .checked_add(ends.len())
            .ok_or("typewriter character count overflow")?;
        incoming.push(Incoming {
            previous,
            boundaries: ends,
            before,
        });
    }
    let mut outgoing = Vec::new();
    let mut deletion_characters = 0usize;
    for index in (0..from.len()).rev().filter(|&index| !retained[index]) {
        let token = &from[index];
        let ends = if typing && !token.is_gutter() {
            text(&token.element)
                .map(boundaries)
                .unwrap_or_else(|| Arc::from([]))
        } else {
            Arc::from([])
        };
        let before = deletion_characters;
        deletion_characters = deletion_characters
            .checked_add(ends.len())
            .ok_or("typewriter deletion count overflow")?;
        outgoing.push(Outgoing {
            index,
            boundaries: ends,
            before,
        });
    }
    characters = characters
        .checked_add(deletion_characters)
        .ok_or("typewriter edit count overflow")?;
    let mut seen = std::collections::HashSet::new();
    let retained_tokens: Vec<_> = source
        .iter()
        .chain(target)
        .chain(&from)
        .chain(&to)
        .filter(|token| seen.insert(Arc::as_ptr(&token.element)))
        .collect();
    let retained = Value::List(List::typed(
        Type::Element,
        retained_tokens
            .iter()
            .map(|token| Value::Element(token.element.clone()))
            .collect(),
    ));
    let mut bytes = MAX_TRANSITION_BYTES;
    let mut items = MAX_TRANSITION_ITEMS;
    ebi_core::value_budget::charge(&retained, &mut bytes, &mut items, MAX_TRANSITION_DEPTH)?;
    let metadata = std::mem::size_of::<Plan>()
        + incoming.len() * std::mem::size_of::<Incoming>()
        + outgoing.len() * std::mem::size_of::<Outgoing>()
        + retained_tokens
            .iter()
            .map(|token| {
                token.key.len() + std::mem::size_of::<Style>() + std::mem::size_of::<Token>()
            })
            .sum::<usize>()
        + incoming
            .iter()
            .map(|item| std::mem::size_of_val(item.boundaries.as_ref()))
            .sum::<usize>()
        + outgoing
            .iter()
            .map(|item| std::mem::size_of_val(item.boundaries.as_ref()))
            .sum::<usize>();
    let size = (MAX_TRANSITION_BYTES - bytes)
        .checked_add(metadata)
        .ok_or("code transition byte size overflow")?;
    if size > MAX_TRANSITION_BYTES {
        return Err("code transition exceeds its retained byte budget".into());
    }
    let value = Arc::new(Plan {
        source: source.clone(),
        target: target.clone(),
        from,
        to,
        incoming,
        outgoing,
        characters,
        deletion_characters,
    });
    cache
        .lock()
        .expect("code transition cache poisoned")
        .insert(key, value.clone(), size);
    Ok(value)
}

fn at(token: &Token) -> Element {
    let mut element = token.element.as_ref().clone();
    element.position = token.position;
    element
}
fn identify(element: &mut Element, suffix: &str) {
    element.id.push_str(suffix);
    if let Some(children) = element.geometry.children()
        && !children.is_empty()
    {
        for child in Arc::make_mut(&mut element.geometry)
            .children_mut()
            .expect("container children")
        {
            identify(child, suffix);
        }
    }
}

fn prefix(element: &mut Element, value: &str, token: &Token) -> Result<f64, String> {
    if token.key.as_ref() == PARAGRAPH {
        element.set(ebi_core::Property::Text, Value::String(value.into()))?;
        return crate::font::portable::resolve_text(element);
    }
    if let Geometry::Text {
        font, size, bounds, ..
    } = element.geometry.as_ref()
    {
        let (geometry, advance) = crate::font::geometry(
            font,
            value.into(),
            *size,
            crate::font::weight_for_bold(token.style.bold.unwrap_or(false)),
            token.style.italic.unwrap_or(false),
        )?;
        let Geometry::Text { bounds: next, .. } = &geometry else {
            unreachable!("shaped text")
        };
        for (axis, coordinate) in element.position.values.iter_mut().enumerate() {
            *coordinate += next.min.values[axis] - bounds.min.values[axis];
        }
        element.geometry = Arc::new(geometry);
        return Ok(advance);
    }
    let children = Arc::make_mut(&mut element.geometry)
        .children_mut()
        .ok_or("typewriter token contains no native text")?;
    let glyph = children
        .iter_mut()
        .find(|child| matches!(child.geometry.as_ref(), Geometry::Text { .. }))
        .ok_or("typewriter token contains no native glyph")?;
    let advance = prefix(glyph, value, token)?;
    for child in children {
        if matches!(child.geometry.as_ref(), Geometry::Box { .. }) {
            child.layout.width = Some(Number {
                value: math::from_f64(advance)?,
                unit: Unit::Length,
            });
        } else if let Geometry::Line { end, .. } = Arc::make_mut(&mut child.geometry) {
            end.values[0] = advance;
        }
    }
    Ok(advance)
}

/// Ordinary text uses the same edit engine with native, unstyled endpoints.
pub(crate) fn text_edit_fragments(
    element: &Element,
    edit: &ebi_core::text::EditFrame,
) -> Result<Vector<Element>, String> {
    let mut source = element.clone();
    source.position = ebi_core::Vec2::zero(Unit::Length);
    source.rotation = 0.into();
    source.scale = 1.into();
    source.opacity = 1.into();
    source.horizontal = Default::default();
    source.reveal = Default::default();
    source.layout.text.cursors = Default::default();
    source.layout.text.cursor_elements = Default::default();
    let Geometry::Text { edit: frame, .. } = Arc::make_mut(&mut source.geometry) else {
        return Err("text edit requires native text".into());
    };
    *frame = None;
    let presentation = &edit.presentation;
    let mut target = source.clone();
    target.set(
        ebi_core::Property::Text,
        Value::String(presentation.to.document.text.clone()),
    )?;
    if presentation.from.options.font != presentation.to.options.font {
        target.set(
            ebi_core::Property::Font,
            Value::Font(presentation.to.options.font.clone()),
        )?;
    }
    crate::font::portable::resolve_text(&mut target)?;
    let style = Arc::new(Style::default());
    let token = |element: Element, revision| Token {
        position: element.position,
        element: Arc::new(element),
        revision,
        key: PARAGRAPH.into(),
        style: style.clone(),
        line: 0,
        column: 0,
    };
    let mut fragments = transition_tokens(
        &Vector::unit(token(source, [0; 32])),
        &Vector::unit(token(target, [1; 32])),
        presentation.progress,
        presentation.appearance,
        presentation.raw_progress,
        presentation.animation,
    )?;
    for fragment in &mut fragments {
        fragment.id.clone_from(&element.id);
    }
    Ok(fragments)
}

// Native code tokens use solid paints. Update existing glyph/decorations in
// place so a theme or selection change does not fade unchanged source text.
fn recolor(element: &mut Element, previous: &Element, progress: Fraction) -> Result<(), String> {
    let previous = if matches!(element.geometry.as_ref(), Geometry::Text { .. }) {
        previous
            .geometry
            .children()
            .and_then(|children| {
                children
                    .iter()
                    .find(|child| matches!(child.geometry.as_ref(), Geometry::Text { .. }))
            })
            .unwrap_or(previous)
    } else {
        previous
    };
    if std::mem::discriminant(element.geometry.as_ref())
        == std::mem::discriminant(previous.geometry.as_ref())
        && let (ebi_core::Paint::Solid(from), ebi_core::Paint::Solid(to)) =
            (&previous.fill, &element.fill)
        && from != to
    {
        element.fill = math::paint::color_lerp(from, to, progress)?.into();
    }
    if element
        .geometry
        .children()
        .is_some_and(|children| !children.is_empty())
    {
        let role = |element: &Element| {
            element
                .id
                .split("/@fragment/")
                .next()
                .unwrap_or(&element.id)
                .rsplit('/')
                .next()
                .unwrap_or("")
                .to_owned()
        };
        for child in Arc::make_mut(&mut element.geometry)
            .children_mut()
            .expect("code children")
        {
            let previous = previous
                .geometry
                .children()
                .and_then(|children| children.iter().find(|old| role(old) == role(child)))
                .unwrap_or(previous);
            recolor(child, previous, progress)?;
        }
    }
    Ok(())
}

/// Blend immutable native endpoints. Typewriter reveals complete Unicode cursor
/// clusters; the completed token uses the exact original target outline.
pub fn transition_tokens(
    from: &Vector<Token>,
    to: &Vector<Token>,
    progress: Fraction,
    appearance: Fraction,
    raw_progress: Fraction,
    animation: PatchAnimation,
) -> Result<Vector<Element>, String> {
    sample(
        from,
        to,
        progress,
        appearance,
        raw_progress,
        animation,
        None,
    )
}

pub(super) fn sample(
    from: &Vector<Token>,
    to: &Vector<Token>,
    progress: Fraction,
    appearance: Fraction,
    raw_progress: Fraction,
    animation: PatchAnimation,
    fold: Option<FoldClip<'_>>,
) -> Result<Vector<Element>, String> {
    let animation = if animation == PatchAnimation::Collapse {
        PatchAnimation::Morph
    } else {
        animation
    };
    if raw_progress <= 0.into() {
        return Ok(from.iter().map(at).collect());
    }
    if raw_progress >= 1.into() {
        return Ok(to.iter().map(at).collect());
    }
    if animation == PatchAnimation::Typewriter
        && from.len() == 1
        && to.len() == 1
        && let Some((old, new)) = from.front().zip(to.front())
        && old.key.as_ref() == PARAGRAPH
        && new.key.as_ref() == PARAGRAPH
    {
        let before = text(&old.element).ok_or("missing source paragraph")?;
        let after = text(&new.element).ok_or("missing target paragraph")?;
        let common = common_graphemes(before, after);
        let old_ends = boundaries(before);
        let new_ends = boundaries(after);
        let deletes = old_ends.len() - common;
        let step = typing_steps(raw_progress, deletes + new_ends.len() - common)?;
        let (token, value, ends, count) = if step <= deletes && before != after {
            (old, before, &old_ends, old_ends.len() - step)
        } else {
            (new, after, &new_ends, common + step - deletes)
        };
        if count == 0 {
            return Ok(Vector::new());
        }
        let mut element = at(token);
        if count < ends.len() {
            prefix(&mut element, &value[..ends[count - 1]], token)?;
        }
        return Ok(Vector::unit(element));
    }
    let plan = plan(from, to, animation)?;
    let from = &plan.from;
    let to = &plan.to;
    let typed = if animation == PatchAnimation::Typewriter {
        typing_steps(raw_progress, plan.characters)?
    } else {
        0
    };
    let [removed_opacity, inserted_opacity] = if animation == PatchAnimation::Morph {
        math::paint::edit_opacities(appearance)?
    } else {
        [math::arithmetic("-", 1.into(), appearance)?, appearance]
    };
    let mut children = Vector::new();
    let mut highlights = Vector::new();
    let mut body = Vector::new();
    for (token, item) in to.iter().zip(&plan.incoming) {
        if fold
            .as_ref()
            .is_some_and(|clip| clip.lines.contains(&token.line))
        {
            body.push_back(at(token));
            continue;
        }
        let layer = if token.is_selection() {
            &mut highlights
        } else {
            &mut children
        };
        let mut element = at(token);
        if let Some(previous) = item.previous {
            let previous = &from[previous];
            if animation == PatchAnimation::Fade
                && (previous.position != token.position
                    || previous.element.opacity != token.element.opacity
                    || previous.style != token.style)
            {
                let mut old = at(previous);
                identify(&mut old, "/@leaving");
                old.opacity = math::visual_product(
                    old.opacity,
                    math::arithmetic("-", 1.into(), appearance)?,
                )?;
                layer.push_back(old);
                element.opacity = math::visual_product(element.opacity, appearance)?;
            } else if animation != PatchAnimation::Fade {
                if token.is_selection()
                    && let (ebi_core::CornerRadius::Fixed(from), ebi_core::CornerRadius::Fixed(to)) =
                        (previous.element.corner_radius(), element.corner_radius())
                    && from != to
                {
                    let radius = math::visual_lerp(*from, *to, appearance)?;
                    element.set_corner_radius(radius.into());
                }
                if previous.position != token.position {
                    for axis in 0..2 {
                        if previous.position.values[axis] != token.position.values[axis] {
                            element.position.values[axis] = math::motion_lerp(
                                previous.position.values[axis],
                                token.position.values[axis],
                                progress,
                                true,
                            )?;
                        }
                    }
                }
                if previous.element.opacity != element.opacity {
                    element.opacity =
                        math::visual_lerp(previous.element.opacity, element.opacity, appearance)?;
                }
                if previous.element.rotation != element.rotation {
                    element.rotation =
                        math::visual_lerp(previous.element.rotation, element.rotation, progress)?;
                }
                if previous.style != token.style {
                    recolor(&mut element, &previous.element, appearance)?;
                }
            }
        } else if animation == PatchAnimation::Typewriter && !item.boundaries.is_empty() {
            let count = typed
                .saturating_sub(plan.deletion_characters)
                .saturating_sub(item.before)
                .min(item.boundaries.len());
            if count == 0 {
                continue;
            }
            if count < item.boundaries.len() {
                let full = text(&element).ok_or("typewriter token has no native text")?;
                let value = full[..item.boundaries[count - 1]].to_owned();
                prefix(&mut element, &value, token)?;
            }
        } else if animation != PatchAnimation::Typewriter {
            element.opacity = math::visual_product(
                element.opacity,
                if token.is_gutter() {
                    appearance
                } else {
                    inserted_opacity
                },
            )?;
        }
        layer.push_back(element);
    }
    for item in &plan.outgoing {
        let token = &from[item.index];
        if fold
            .as_ref()
            .is_some_and(|clip| clip.lines.contains(&token.line))
        {
            body.push_front(at(token));
            continue;
        }
        let mut old = at(token);
        identify(&mut old, "/@leaving");
        if animation == PatchAnimation::Typewriter && !item.boundaries.is_empty() {
            let count = item
                .boundaries
                .len()
                .saturating_sub(typed.saturating_sub(item.before));
            if count == 0 {
                continue;
            }
            if count < item.boundaries.len() {
                let full = text(&old).ok_or("typewriter token has no native text")?;
                let value = full[..item.boundaries[count - 1]].to_owned();
                prefix(&mut old, &value, token)?;
            }
        } else {
            old.opacity = math::visual_product(
                old.opacity,
                if token.is_gutter() {
                    math::arithmetic("-", 1.into(), appearance)?
                } else {
                    removed_opacity
                },
            )?;
        }
        if token.is_selection() {
            highlights.push_back(old);
        } else {
            children.push_back(old);
        }
    }
    if let Some(clip) = fold.filter(|clip| clip.height > 0. && !body.is_empty()) {
        children.push_back(clip.clip(body)?);
    }
    highlights.append(children);
    Ok(highlights)
}

#[cfg(test)]
mod tests {
    use super::boundaries;
    #[test]
    fn cursor_boundaries_keep_zwj_flags_and_combining_sequences_whole() {
        let text = "👩‍💻🇺🇳e\u{301}";
        assert_eq!(
            boundaries(text).as_ref(),
            &["👩‍💻".len(), "👩‍💻🇺🇳".len(), text.len()]
        );
        assert!(boundaries("").is_empty());
    }
}
