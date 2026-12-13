//! One transition engine for every code view, including signal-controlled styles.
mod correspondence;
mod fragments;
use super::{MAX_CACHE_BYTES, box_element, length_f64, retained_bytes};
use ebi_core::{
    Element, Fraction, Geometry, Number, Unit, Value,
    cache::SharedCache,
    code::view::{PatchAnimation, Token},
    math,
};
use imbl::Vector;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

const MAX_TRANSITION_ENTRIES: usize = 128;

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
        let mut viewport = box_element(
            format!("{}/@fold-body", self.id),
            [0., self.top],
            [length_f64(self.width)?, length_f64(self.height)?],
            ebi_core::Color::from([0.into(); 4]),
            Default::default(),
            children,
        );
        viewport.layout.overflow_y = ebi_core::Overflow::Hidden;
        Ok(viewport)
    }
}

fn same_revision(from: &Vector<Token>, to: &Vector<Token>) -> bool {
    from.front()
        .zip(to.front())
        .is_some_and(|(a, b)| a.revision == b.revision)
}

struct TypedItem {
    index: Option<usize>,
    boundaries: Arc<[usize]>,
    before: usize,
}
struct Plan {
    source: Vector<Token>,
    target: Vector<Token>,
    from: Vector<Token>,
    to: Vector<Token>,
    incoming: Vec<TypedItem>,
    outgoing: Vec<TypedItem>,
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

fn edit_opacities(
    animation: PatchAnimation,
    appearance: Fraction,
) -> Result<[Fraction; 3], String> {
    let inv = math::arithmetic("-", 1.into(), appearance)?;
    let [removed, inserted] =
        if matches!(animation, PatchAnimation::Morph | PatchAnimation::Collapse) {
            math::paint::edit_opacities(appearance)?
        } else {
            [inv, appearance]
        };
    Ok([inv, removed, inserted])
}

fn plan(
    source: &Vector<Token>,
    target: &Vector<Token>,
    animation: PatchAnimation,
) -> Result<Arc<Plan>, String> {
    static CACHE: SharedCache<(usize, usize, u8), Plan> =
        SharedCache::new(MAX_CACHE_BYTES, MAX_TRANSITION_ENTRIES);
    let key = (
        std::ptr::from_ref(source) as usize,
        std::ptr::from_ref(target) as usize,
        animation as u8,
    );
    if let Some(plan) = CACHE.get(&key)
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
    let (mut characters, mut last_typed) = (0usize, None::<(usize, usize)>);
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
        incoming.push(TypedItem {
            index: previous,
            boundaries: ends,
            before,
        });
    }
    let mut outgoing = Vec::new();
    let mut deletion_characters = 0usize;
    for index in (0..from.len()).rev().filter(|&i| !retained[i]) {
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
        outgoing.push(TypedItem {
            index: Some(index),
            boundaries: ends,
            before,
        });
    }
    characters = characters
        .checked_add(deletion_characters)
        .ok_or("typewriter edit count overflow")?;
    let mut seen = std::collections::HashSet::new();
    let retained_tokens = source
        .iter()
        .chain(target)
        .chain(&from)
        .chain(&to)
        .filter(|token| seen.insert(Arc::as_ptr(&token.element)));
    let metadata = std::mem::size_of::<Plan>()
        + (incoming.len() + outgoing.len()) * std::mem::size_of::<TypedItem>()
        + incoming
            .iter()
            .chain(&outgoing)
            .map(|item| std::mem::size_of_val(item.boundaries.as_ref()))
            .sum::<usize>();
    let size = retained_bytes(retained_tokens, [], &[], metadata, "code transition")?;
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
    CACHE.lock().insert(key, value.clone(), size);
    Ok(value)
}

pub(super) fn at(token: &Token) -> Element {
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
            child.layout.width = Some(length_f64(advance)?);
        } else if let Geometry::Line { end, .. } = Arc::make_mut(&mut child.geometry) {
            end.values[0] = advance;
        }
    }
    Ok(advance)
}

/// Ordinary text uses the same edit semantics directly on native endpoints.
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
    let p = &edit.presentation;
    let mut target = source.clone();
    target.set(
        ebi_core::Property::Text,
        Value::String(p.to.document.text.clone()),
    )?;
    let same_font = p.from.options.font == p.to.options.font;
    if !same_font {
        target.set(
            ebi_core::Property::Font,
            Value::Font(p.to.options.font.clone()),
        )?;
    }
    crate::font::portable::resolve_text(&mut target)?;
    if p.raw_progress <= 0.into() {
        return Ok(Vector::unit(source));
    }
    if p.raw_progress >= 1.into() {
        return Ok(Vector::unit(target));
    }
    if p.animation == PatchAnimation::Typewriter {
        let before = text(&source).ok_or("missing source paragraph")?.to_owned();
        let after = text(&target).ok_or("missing target paragraph")?.to_owned();
        let common = common_graphemes(&before, &after);
        let (old_ends, new_ends) = (boundaries(&before), boundaries(&after));
        let deletes = old_ends.len() - common;
        let step = typing_steps(p.raw_progress, deletes + new_ends.len() - common)?;
        let (mut chosen, full, ends, count) = if step <= deletes && before != after {
            let count = old_ends.len() - step;
            (source, before, old_ends, count)
        } else {
            (target, after, new_ends, common + step - deletes)
        };
        if count == 0 {
            return Ok(Vector::new());
        }
        if count < ends.len() {
            chosen.set(
                ebi_core::Property::Text,
                Value::String(full[..ends[count - 1]].into()),
            )?;
            crate::font::portable::resolve_text(&mut chosen)?;
        }
        return Ok(Vector::unit(chosen));
    }
    if same_font && text(&source) == text(&target) {
        return Ok(Vector::unit(target));
    }
    let [_, removed, inserted] = edit_opacities(p.animation, p.appearance)?;
    target.opacity = inserted;
    source.opacity = removed;
    Ok(Vector::from_iter([target, source]))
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
        fn role(el: &Element) -> &str {
            el.id
                .split("/@fragment/")
                .next()
                .unwrap_or(&el.id)
                .rsplit('/')
                .next()
                .unwrap_or("")
        }
        for child in Arc::make_mut(&mut element.geometry)
            .children_mut()
            .expect("code children")
        {
            let child_role = role(child).to_owned();
            let previous = previous
                .geometry
                .children()
                .and_then(|children| children.iter().find(|old| role(old) == child_role))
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

fn truncate_token(
    element: &mut Element,
    token: &Token,
    boundaries: &[usize],
    count: usize,
) -> Result<bool, String> {
    if count == 0 {
        return Ok(false);
    }
    if count < boundaries.len() {
        let full = text(element).ok_or("typewriter token has no native text")?;
        let value = full[..boundaries[count - 1]].to_owned();
        prefix(element, &value, token)?;
    }
    Ok(true)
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
    let plan = plan(from, to, animation)?;
    let (from, to) = (&plan.from, &plan.to);
    let typed = if animation == PatchAnimation::Typewriter {
        typing_steps(raw_progress, plan.characters)?
    } else {
        0
    };
    let [inv_appearance, removed_opacity, inserted_opacity] =
        edit_opacities(animation, appearance)?;
    let (mut children, mut highlights, mut body) = (Vector::new(), Vector::new(), Vector::new());
    let mut push = |token: &Token, el: Element| {
        if token.is_selection() {
            highlights.push_back(el);
        } else {
            children.push_back(el);
        }
    };
    let in_fold = |line: usize| fold.as_ref().is_some_and(|clip| clip.lines.contains(&line));
    for (token, item) in to.iter().zip(&plan.incoming) {
        if in_fold(token.line) {
            body.push_back(at(token));
            continue;
        }
        let mut element = at(token);
        if let Some(previous) = item.index.map(|i| &from[i]) {
            if animation == PatchAnimation::Fade
                && (previous.position != token.position
                    || previous.element.opacity != token.element.opacity
                    || previous.style != token.style)
            {
                let mut old = at(previous);
                identify(&mut old, "/@leaving");
                old.opacity = math::visual_product(old.opacity, inv_appearance)?;
                push(token, old);
                element.opacity = math::visual_product(element.opacity, appearance)?;
            } else if animation != PatchAnimation::Fade {
                if token.is_selection()
                    && let (ebi_core::CornerRadius::Fixed(a), ebi_core::CornerRadius::Fixed(b)) =
                        (previous.element.corner_radius(), element.corner_radius())
                    && a != b
                {
                    element.set_corner_radius(math::visual_lerp(*a, *b, appearance)?.into());
                }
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
            if !truncate_token(&mut element, token, &item.boundaries, count)? {
                continue;
            }
        } else if animation != PatchAnimation::Typewriter {
            let factor = if token.is_gutter() {
                appearance
            } else {
                inserted_opacity
            };
            element.opacity = math::visual_product(element.opacity, factor)?;
        }
        push(token, element);
    }
    for item in &plan.outgoing {
        let token = &from[item.index.expect("outgoing token index")];
        if in_fold(token.line) {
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
            if !truncate_token(&mut old, token, &item.boundaries, count)? {
                continue;
            }
        } else {
            let factor = if token.is_gutter() {
                inv_appearance
            } else {
                removed_opacity
            };
            old.opacity = math::visual_product(old.opacity, factor)?;
        }
        push(token, old);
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
