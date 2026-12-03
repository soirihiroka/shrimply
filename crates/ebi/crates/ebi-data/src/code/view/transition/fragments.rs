//! Sub-token edit identity, prepared once with the transition plan. Native runs
//! stay intact everywhere except the changed tokens, preserving ligatures and
//! avoiding the per-character draw overhead of globally splitting the document.
use super::{at, boundaries, common_graphemes, correspondence, identify, prefix, text};
use ebi_core::{Geometry, code::view::Token};
use imbl::Vector;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

type Prepared = (Vector<Token>, Vector<Token>, Vec<Option<usize>>);

pub(super) fn prepare(
    from: &Vector<Token>,
    to: &Vector<Token>,
    typing: bool,
) -> Result<Prepared, String> {
    let mut work = super::MAX_TRANSITION_ITEMS;
    let leading = typing
        .then(|| split_leading_prefix(from, to, &mut work))
        .transpose()?
        .flatten();
    let (from, to) = leading.as_ref().map_or((from, to), |(a, b)| (a, b));
    let matches = correspondence::matches(from, to, typing);
    // Same-source fold/selection changes already have exact source coordinates.
    // Never match a hidden token to an unrelated visible repeated word.
    if from
        .front()
        .zip(to.front())
        .is_some_and(|(a, b)| a.revision == b.revision)
    {
        if to.iter().zip(&matches).all(|(token, matched)| {
            token.key.split(':').next() != Some("token") || matched.is_some()
        }) {
            return Ok((from.clone(), to.clone(), matches));
        }
        return reflow(from, to, typing);
    }
    let mut retained = vec![false; from.len()];
    for previous in matches.iter().flatten() {
        retained[*previous] = true;
    }
    let mut replacements = vec![None; to.len()];
    let mut cursor = 0;
    let mut previous = None;
    while cursor < to.len() {
        if let Some(index) = matches[cursor] {
            previous = Some(index);
            cursor += 1;
            continue;
        }
        let start = cursor;
        while cursor < to.len() && matches[cursor].is_none() {
            cursor += 1;
        }
        let old_start = previous.map_or(0, |index| index + 1);
        let old_end = matches.get(cursor).copied().flatten().unwrap_or(from.len());
        // Only pair an equally sized, ordered replacement span bounded by
        // unchanged context. Moved/ambiguous blocks retain the ordinary diff.
        if old_end < old_start || !typing && old_end - old_start != cursor - start {
            continue;
        }
        for (new, old) in (start..cursor).zip(old_start..old_end) {
            if !retained[old] {
                replacements[new] = Some(old);
            }
        }
    }
    let mut old_parts = vec![None; from.len()];
    let mut new_parts = vec![None; to.len()];
    let mut split = false;
    for (new, old) in replacements.into_iter().enumerate() {
        let Some(old) = old else {
            continue;
        };
        if from[old].key.split(':').next() != to[new].key.split(':').next() {
            continue;
        }
        // A shaped paragraph may wrap or run right-to-left. Keep its native
        // run intact instead of placing fragments by one horizontal advance.
        if from[old].key.as_ref() == super::PARAGRAPH {
            continue;
        }
        let (Some(a), Some(b)) = (text(&from[old].element), text(&to[new].element)) else {
            continue;
        };
        // Most replacements share no visible edge. Avoid native grapheme work
        // for those whole-token substitutions.
        if a.chars().next() != b.chars().next() && a.chars().next_back() != b.chars().next_back() {
            continue;
        }
        let a_ends = boundaries(a);
        let b_ends = boundaries(b);
        let a_starts: Vec<_> = std::iter::once(0).chain(a_ends.iter().copied()).collect();
        let b_starts: Vec<_> = std::iter::once(0).chain(b_ends.iter().copied()).collect();
        let head = common_graphemes(a, b);
        let mut tail = 0;
        while !typing && tail < a_ends.len().min(b_ends.len()) - head {
            let ai = a_ends.len() - 1 - tail;
            let bi = b_ends.len() - 1 - tail;
            if a[a_starts[ai]..a_ends[ai]] != b[b_starts[bi]..b_ends[bi]] {
                break;
            }
            tail += 1;
        }
        if head == 0 && tail == 0 {
            continue;
        }
        let old_cuts = [0, a_starts[head], a_starts[a_ends.len() - tail], a.len()];
        let new_cuts = [0, b_starts[head], b_starts[b_ends.len() - tail], b.len()];
        old_parts[old] = Some(parts(&from[old], &old_cuts, &mut work)?);
        new_parts[new] = Some(parts(&to[new], &new_cuts, &mut work)?);
        split = true;
    }
    if !split {
        return Ok((from.clone(), to.clone(), matches));
    }
    let from = expand(from, old_parts);
    let to = expand(to, new_parts);
    let matches = correspondence::matches(&from, &to, typing);
    Ok((from, to, matches))
}

fn split_leading_prefix(
    from: &Vector<Token>,
    to: &Vector<Token>,
    work: &mut usize,
) -> Result<Option<(Vector<Token>, Vector<Token>)>, String> {
    fn source_tokens(tokens: &Vector<Token>) -> impl Iterator<Item = (usize, &Token, &str)> {
        tokens.iter().enumerate().filter_map(|(index, token)| {
            if token.is_gutter() {
                return None;
            }
            Some((index, token, text(&token.element)?))
        })
    }
    for ((i, old, a), (j, new, b)) in source_tokens(from).zip(source_tokens(to)) {
        if (old.line, old.column) != (new.line, new.column)
            || old.key.split(':').next() != new.key.split(':').next()
        {
            break;
        }
        if a == b {
            continue;
        }
        let head = common_graphemes(a, b);
        if head != 0 {
            let mut split = |tokens: &Vector<Token>, index, word: &str| {
                let cut = boundaries(word)[head - 1];
                let mut output = tokens.clone();
                if cut < word.len() {
                    let fragments = parts(&tokens[index], &[0, cut, word.len()], work)?;
                    replace(&mut output, index, fragments);
                }
                Ok::<_, String>(output)
            };
            return Ok(Some((split(from, i, a)?, split(to, j, b)?)));
        }
        break;
    }
    Ok(None)
}

fn expand(tokens: &Vector<Token>, fragments: Vec<Option<Vec<Token>>>) -> Vector<Token> {
    // Keep all untouched vector branches shared with the endpoint; a one-
    // word edit must not rebuild the entire token vector's storage.
    let mut expanded = tokens.clone();
    for (index, parts) in fragments.into_iter().enumerate().rev() {
        if let Some(parts) = parts {
            replace(&mut expanded, index, parts);
        }
    }
    expanded
}

fn replace(tokens: &mut Vector<Token>, index: usize, parts: Vec<Token>) {
    tokens.remove(index);
    for part in parts.into_iter().rev() {
        tokens.insert(index, part);
    }
}

fn reflow(from: &Vector<Token>, to: &Vector<Token>, typing: bool) -> Result<Prepared, String> {
    let mut boundaries: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for token in from.iter().chain(to) {
        if token.key.split(':').next() != Some("token") {
            continue;
        }
        if let Some(word) = text(&token.element) {
            let line = boundaries.entry(token.line).or_default();
            line.insert(token.column);
            line.insert(
                token
                    .column
                    .checked_add(word.chars().count())
                    .ok_or("code fragment column overflow")?,
            );
        }
    }
    let mut work = super::MAX_TRANSITION_ITEMS;
    let mut split = |tokens: &Vector<Token>| -> Result<Vector<Token>, String> {
        let mut replacements = vec![None; tokens.len()];
        for (index, token) in tokens.iter().enumerate() {
            if token.key.split(':').next() != Some("token") {
                continue;
            }
            let Some(word) = text(&token.element) else {
                continue;
            };
            let offsets: Vec<_> = word
                .char_indices()
                .map(|(at, _)| at)
                .chain(std::iter::once(word.len()))
                .collect();
            let end = token
                .column
                .checked_add(offsets.len() - 1)
                .ok_or("code fragment column overflow")?;
            let cuts = boundaries[&token.line].range((
                std::ops::Bound::Excluded(token.column),
                std::ops::Bound::Excluded(end),
            ));
            let mut bytes = vec![0];
            bytes.extend(cuts.map(|column| offsets[column - token.column]));
            if bytes.len() == 1 {
                continue;
            }
            bytes.push(word.len());
            replacements[index] = Some(parts(token, &bytes, &mut work)?);
        }
        Ok(expand(tokens, replacements))
    };
    let from = split(from)?;
    let to = split(to)?;
    let matches = correspondence::matches(&from, &to, typing);
    Ok((from, to, matches))
}

fn parts(token: &Token, cuts: &[usize], work: &mut usize) -> Result<Vec<Token>, String> {
    let source = text(&token.element).ok_or("code transition token has no native text")?;
    let cost = cuts
        .windows(2)
        .filter(|pair| pair[0] != pair[1])
        .try_fold(0usize, |total, pair| total.checked_add(pair[1]))
        .ok_or("code fragment preparation work overflow")?;
    *work=work.checked_sub(cost).ok_or("code transition fragment preparation exceeds its shaping work budget; reduce the displayed source or the number of changed wrap boundaries")?;
    let mut output = Vec::new();
    for range in cuts.windows(2) {
        let (start, end) = (range[0], range[1]);
        if start == end {
            continue;
        }
        let mut element = at(token);
        let offset = if start == 0 {
            0.
        } else {
            let mut preceding = element.clone();
            prefix(&mut preceding, &source[..start], token)?
        };
        let advance = prefix(&mut element, &source[start..end], token)?;
        element.position.values[0] += offset;
        identify(&mut element, &format!("/@fragment/{start}:{end}"));
        if matches!(element.geometry.as_ref(), Geometry::Box { .. }) {
            element.layout.width = Some(ebi_core::Number {
                value: ebi_core::math::from_f64(advance)?,
                unit: ebi_core::Unit::Length,
            });
        }
        let mut fragment = token.clone();
        fragment.key = format!(
            "{}:{}",
            token.key.split(':').next().unwrap_or("token"),
            &source[start..end]
        )
        .into();
        fragment.column += source[..start].chars().count();
        fragment.position = element.position;
        fragment.element = Arc::new(element);
        output.push(fragment);
    }
    Ok(output)
}
