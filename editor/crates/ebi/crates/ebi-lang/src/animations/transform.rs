//! Lower each pair to one contour track plus the ordinary appearance and placement tracks.
use super::*;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
};

fn check(element: &Element, context: &mut Context<'_>) -> Result<(), String> {
    let cost = match element.geometry.as_ref() {
        Geometry::Path { segments, .. } => segments.len(),
        Geometry::Outline { outline, .. } => outline.len(),
        Geometry::Box { children, .. } if children.is_empty() => 1,
        _ => return Err("transform requires Paths, Outlines, or empty Boxes".into()),
    };
    context.charge_work(cost)?;
    if element.layout.material.is_some()
        || element.layout.clips()
        || element.layout.plot.is_some()
        || element.layout.padding != 0.into()
        || !matches!(element.fill, Paint::Solid(_))
    {
        return Err("transform requires solid shapes without material, clipping or padding".into());
    }
    if context.animation.reactive.properties(&element.id).is_some() {
        return Err(format!(
            "transform requires a static shape, but '{}' has reactive properties",
            element.id
        ));
    }
    Ok(())
}

fn shape(element: &Element) -> (&Geometry, Option<Number>, Option<Number>, CornerStyle) {
    (
        &element.geometry,
        element.layout.width,
        element.layout.height,
        element.layout.corner_style,
    )
}

// Claim equal geometry in encounter order, then pair remaining shapes in list order.
fn pairing(owners: &[Arc<Element>], others: &[Arc<Element>]) -> Result<Vec<usize>, String> {
    let mut by_shape = BTreeMap::<_, VecDeque<_>>::new();
    for (i, element) in others.iter().enumerate() {
        by_shape
            .entry(digest_json(&shape(element))?)
            .or_default()
            .push_back(i);
    }
    let mut used = vec![false; others.len()];
    let mut pairs = Vec::with_capacity(owners.len());
    for owner in owners {
        let next = by_shape
            .get_mut(&digest_json(&shape(owner))?)
            .and_then(VecDeque::pop_front);
        if let Some(index) = next {
            used[index] = true;
        }
        pairs.push(next);
    }
    let mut rest = used
        .iter()
        .enumerate()
        .filter_map(|(i, &used)| (!used).then_some(i));
    Ok(pairs
        .into_iter()
        .map(|p| p.or_else(|| rest.next()).expect("equal shape counts"))
        .collect())
}

pub(super) fn schedule(
    owners: &[Arc<Element>],
    args: Args<'_>,
    copy: bool,
    context: &mut Context<'_>,
) -> Result<(), String> {
    let others = args.elements(if copy { "from" } else { "to" })?;
    if owners.len() != others.len() {
        return Err("transform requires equal numbers of source and destination shapes".into());
    }
    let mut ids = BTreeSet::new();
    for element in owners {
        if !ids.insert(&element.id) {
            return Err("transform cannot write the same element twice".into());
        }
        check(element, context)?;
    }
    for element in &others {
        if copy && ids.contains(&element.id) {
            return Err(
                "transform_from_copy requires separate source and destination elements".into(),
            );
        }
        check(element, context)?;
    }
    // Snapshot each source once at the start, including preceding moves and morphs.
    let sources = if copy { &others[..] } else { owners };
    let sources = sources
        .iter()
        .map(|source| {
            if !context.animation.tracks.contains_key(&source.id) {
                return Ok(source.clone());
            }
            context
                .animation
                .sample_element(source, *context.cursor)
                .map(Arc::new)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (current, templates) = if copy {
        (owners, &sources[..])
    } else {
        (&sources[..], &others[..])
    };
    let order = if args.bool_or("match_shapes", false)? {
        pairing(current, templates)?
    } else {
        (0..owners.len()).collect()
    };
    for ((owner, a), index) in owners.iter().zip(current).zip(order) {
        let b = &templates[index];
        let (from, to) = if copy { (b, a) } else { (a, b) };
        if from.layout.x_align != to.layout.x_align
            || from.layout.y_align != to.layout.y_align
            || from.layout.stroke_style != to.layout.stroke_style
            || from.stroke != to.stroke
            || from.layout.effects != to.layout.effects
            || from.horizontal != to.horizontal
            || from.reveal.progress != to.reveal.progress
            || from.reveal.span != to.reveal.span
        {
            return Err("transform requires matching alignments, stroke styles, effects, stretch and reveal".into());
        }
        // Matching geometry keeps its original vector curves and render cache identity.
        let morph = shape(from) != shape(to)
            || copy
                && context
                    .animation
                    .tracks
                    .get(&owner.id)
                    .is_some_and(|tracks| tracks.contains_key(&Property::Morph));
        let mut motions = Vec::with_capacity(6);
        for property in [
            Property::Morph,
            Property::Position,
            Property::Rotation,
            Property::Scale,
            Property::Fill,
            Property::Opacity,
        ] {
            if property == Property::Morph && !morph {
                continue;
            }
            let endpoint = |element: &Arc<Element>| {
                if property == Property::Morph {
                    Ok(Value::Element(element.clone()))
                } else {
                    element.property(property)
                }
            };
            let (start, end) = (endpoint(from)?, endpoint(to)?);
            motions.push(Motion {
                element: owner.as_ref().clone(),
                property,
                from: Some(start),
                to: end,
                reveal: None,
                horizontal: None,
                easing: None,
            });
        }
        context.schedule(&motions)?;
        if morph
            && let Some(morph) = context
                .animation
                .tracks
                .get(&owner.id)
                .and_then(|tracks| tracks.get(&Property::Morph))
                .and_then(|tracks| tracks.back())
                .and_then(|track| track.morph.as_ref())
        {
            let bytes = morph.retained_bytes();
            *context.retained_bytes = context
                .retained_bytes
                .checked_sub(bytes)
                .ok_or("transform exceeds the retained geometry budget")?;
            context.charge_work(bytes / size_of::<[f64; 2]>())?;
        }
    }
    Ok(())
}
