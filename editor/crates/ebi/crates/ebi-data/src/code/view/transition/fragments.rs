//! Sub-token edit identity, prepared once with the transition plan. Native runs
//! stay intact everywhere except the changed tokens, preserving ligatures and
//! avoiding the per-character draw overhead of globally splitting the document.
use super::super::{MAX_CACHE_ITEMS, length_f64, token_tag};
use super::{
    at, boundaries, common_graphemes, correspondence, identify, prefix, same_revision, text,
};
use ebi_core::{Geometry, code::view::Token};
use imbl::Vector;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
use unicode_segmentation::UnicodeSegmentation;

type Prepared = (Vector<Token>, Vector<Token>, Vec<Option<usize>>);

fn apply_edits(tokens: &Vector<Token>, edits: Vec<(usize, Vec<Token>)>) -> Vector<Token> {
    // Keep all untouched vector branches shared with the endpoint.
    let mut expanded = tokens.clone();
    for (index, fragments) in edits.into_iter().rev() {
        expanded.remove(index);
        for part in fragments.into_iter().rev() {
            expanded.insert(index, part);
        }
    }
    expanded
}

fn split_tokens(
    tokens: &Vector<Token>,
    work: &mut usize,
    mut cuts_for: impl FnMut(&Token, &str) -> Result<Option<Vec<usize>>, String>,
) -> Result<Vector<Token>, String> {
    let mut edits = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        if let Some(word) = text(&token.element)
            && let Some(cuts) = cuts_for(token, word)?
        {
            edits.push((index, parts(token, &cuts, work)?));
        }
    }
    Ok(if edits.is_empty() {
        tokens.clone()
    } else {
        apply_edits(tokens, edits)
    })
}

pub(super) fn prepare(
    from: &Vector<Token>,
    to: &Vector<Token>,
    typing: bool,
) -> Result<Prepared, String> {
    let mut work = MAX_CACHE_ITEMS;
    let leading = typing
        .then(|| split_leading_prefix(from, to, &mut work))
        .transpose()?;
    let (from, to) = leading.as_ref().map_or((from, to), |[a, b]| (a, b));
    let matches = correspondence::matches(from, to, typing);
    // Same-source fold/selection changes already have exact source coordinates.
    // Never match a hidden token to an unrelated visible repeated word.
    if same_revision(from, to) {
        if to
            .iter()
            .zip(&matches)
            .all(|(token, matched)| token_tag(token) != "token" || matched.is_some())
        {
            return Ok((from.clone(), to.clone(), matches));
        }
        return reflow(from, to, typing);
    }
    let mut retained = vec![false; from.len()];
    for &previous in matches.iter().flatten() {
        retained[previous] = true;
    }
    let (mut old_edits, mut new_edits) = (Vec::new(), Vec::new());
    let (mut cursor, mut previous) = (0, None);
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
            if retained[old] || token_tag(&from[old]) != token_tag(&to[new]) {
                continue;
            }
            let (Some(a), Some(b)) = (text(&from[old].element), text(&to[new].element)) else {
                continue;
            };
            if a.chars().next() != b.chars().next()
                && a.chars().next_back() != b.chars().next_back()
            {
                continue;
            }
            let (a_ends, b_ends) = (boundaries(a), boundaries(b));
            let head = common_graphemes(a, b);
            let tail = if typing {
                0
            } else {
                a.graphemes(true)
                    .rev()
                    .zip(b.graphemes(true).rev())
                    .take(a_ends.len().min(b_ends.len()) - head)
                    .take_while(|(x, y)| x == y)
                    .count()
            };
            if head == 0 && tail == 0 {
                continue;
            }
            let cut = |ends: &[usize], k| if k == 0 { 0 } else { ends[k - 1] };
            let old_cuts = [
                0,
                cut(&a_ends, head),
                cut(&a_ends, a_ends.len() - tail),
                a.len(),
            ];
            let new_cuts = [
                0,
                cut(&b_ends, head),
                cut(&b_ends, b_ends.len() - tail),
                b.len(),
            ];
            old_edits.push((old, parts(&from[old], &old_cuts, &mut work)?));
            new_edits.push((new, parts(&to[new], &new_cuts, &mut work)?));
            retained[old] = true;
        }
    }
    if old_edits.is_empty() {
        return Ok((from.clone(), to.clone(), matches));
    }
    old_edits.sort_by_key(|(index, _)| *index);
    let from = apply_edits(from, old_edits);
    let to = apply_edits(to, new_edits);
    let matches = correspondence::matches(&from, &to, typing);
    Ok((from, to, matches))
}

fn split_leading_prefix(
    from: &Vector<Token>,
    to: &Vector<Token>,
    work: &mut usize,
) -> Result<[Vector<Token>; 2], String> {
    fn source_tokens(tokens: &Vector<Token>) -> impl Iterator<Item = (usize, &Token, &str)> {
        tokens.iter().enumerate().filter_map(|(index, token)| {
            (!token.is_gutter()).then(|| text(&token.element).map(|word| (index, token, word)))?
        })
    }
    for ((i, old, a), (j, new, b)) in source_tokens(from).zip(source_tokens(to)) {
        if (old.line, old.column) != (new.line, new.column) || token_tag(old) != token_tag(new) {
            break;
        }
        if a == b {
            continue;
        }
        let head = common_graphemes(a, b);
        if head != 0 {
            let mut split_one = |tokens: &Vector<Token>, index, word: &str| {
                let cut = boundaries(word)[head - 1];
                if cut < word.len() {
                    Ok(apply_edits(
                        tokens,
                        vec![(index, parts(&tokens[index], &[0, cut, word.len()], work)?)],
                    ))
                } else {
                    Ok::<_, String>(tokens.clone())
                }
            };
            return Ok([split_one(from, i, a)?, split_one(to, j, b)?]);
        }
        break;
    }
    Ok([from.clone(), to.clone()])
}

fn reflow(from: &Vector<Token>, to: &Vector<Token>, typing: bool) -> Result<Prepared, String> {
    let mut cols: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for token in from.iter().chain(to).filter(|t| token_tag(t) == "token") {
        if let Some(word) = text(&token.element) {
            let line = cols.entry(token.line).or_default();
            line.insert(token.column);
            line.insert(
                token
                    .column
                    .checked_add(word.chars().count())
                    .ok_or("code fragment column overflow")?,
            );
        }
    }
    let mut work = MAX_CACHE_ITEMS;
    let cuts_for = |token: &Token, word: &str| -> Result<Option<Vec<usize>>, String> {
        if token_tag(token) != "token" {
            return Ok(None);
        }
        let offsets: Vec<_> = word
            .char_indices()
            .map(|(at, _)| at)
            .chain(std::iter::once(word.len()))
            .collect();
        let end = token
            .column
            .checked_add(offsets.len() - 1)
            .ok_or("code fragment column overflow")?;
        let cuts = cols[&token.line].range((
            std::ops::Bound::Excluded(token.column),
            std::ops::Bound::Excluded(end),
        ));
        let mut bytes = vec![0];
        bytes.extend(cuts.map(|column| offsets[column - token.column]));
        if bytes.len() == 1 {
            return Ok(None);
        }
        bytes.push(word.len());
        Ok(Some(bytes))
    };
    let from = split_tokens(from, &mut work, cuts_for)?;
    let to = split_tokens(to, &mut work, cuts_for)?;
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
    *work = work.checked_sub(cost).ok_or("code transition fragment preparation exceeds its shaping work budget; reduce the displayed source or the number of changed wrap boundaries")?;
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
            element.layout.width = Some(length_f64(advance)?);
        }
        let mut fragment = token.clone();
        fragment.key = format!("{}:{}", token_tag(token), &source[start..end]).into();
        fragment.column += source[..start].chars().count();
        fragment.position = element.position;
        fragment.element = Arc::new(element);
        output.push(fragment);
    }
    Ok(output)
}
