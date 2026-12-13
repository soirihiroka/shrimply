//! Ordered edit identity, with exact source coordinates for fold-only changes.
use super::super::token_tag;
use super::same_revision;
use crate::font::portable::FontKey;
use ebi_core::code::view::Token;
use imbl::Vector;
use std::collections::BTreeMap;

// Both the number of frontier entries retained for reconstruction and token
// comparisons consume this budget. A wholesale rewrite cannot trigger quadratic
// work: ambiguous unmatched tokens simply leave/enter instead of stealing identity.
const MAX_MATCH_WORK: usize = 1_000_000;

// Styling is presentation, not source identity. A selection/theme change must
// recolor a stable glyph instead of deleting it and inserting a translucent copy.
fn identity(token: &Token, typing: bool) -> (&str, &str, Option<FontKey>) {
    let (text, font) = super::native_text(&token.element)
        .map_or((token.key.as_ref(), None), |(text, font)| {
            (text, (!typing).then(|| FontKey::of(font)))
        });
    (token_tag(token), text, font)
}

pub(super) fn matches(
    from: &Vector<Token>,
    to: &Vector<Token>,
    typing: bool,
) -> Vec<Option<usize>> {
    let mut output = vec![None; to.len()];
    if same_revision(from, to) {
        let old: BTreeMap<_, _> = from
            .iter()
            .enumerate()
            .map(|(index, token)| ((token.line, token.column, identity(token, typing)), index))
            .collect();
        for (index, token) in to.iter().enumerate() {
            output[index] = old
                .get(&(token.line, token.column, identity(token, typing)))
                .copied();
        }
        return output;
    }
    let authored = |token: &Token| !typing || (!token.is_selection() && !token.is_gutter());
    let old = from.iter().enumerate().filter(|(_, token)| authored(token));
    let new = to.iter().enumerate().filter(|(_, token)| authored(token));
    let (mut old_start, mut new_start) = (0, 0);
    for ((i, before), (j, after)) in old.zip(new) {
        if identity(before, typing) != identity(after, typing) {
            break;
        }
        output[j] = Some(i);
        (old_start, new_start) = (i + 1, j + 1);
    }
    let (mut old_end, mut new_end) = (from.len(), to.len());
    while old_end > old_start
        && new_end > new_start
        && identity(&from[old_end - 1], typing) == identity(&to[new_end - 1], typing)
    {
        old_end -= 1;
        new_end -= 1;
        output[new_end] = Some(old_end);
    }
    ordered(
        old_end - old_start,
        new_end - new_start,
        &mut output[new_start..new_end],
        |old, new| {
            identity(&from[old_start + old], typing) == identity(&to[new_start + new], typing)
        },
    );
    for index in output[new_start..new_end].iter_mut().flatten() {
        *index += old_start;
    }
    if typing {
        return output;
    }

    // A unique moved identifier can still morph across the ordered edit path.
    // Repeated words never use this fallback: their identity requires context.
    let mut unique: BTreeMap<_, [(Option<usize>, usize); 2]> = BTreeMap::new();
    for (side, tokens) in [from, to].into_iter().enumerate() {
        for (index, token) in tokens.iter().enumerate() {
            let slot = &mut unique.entry(identity(token, false)).or_default()[side];
            slot.0 = Some(index);
            slot.1 += 1;
        }
    }
    for [(old, oc), (new, nc)] in unique.into_values() {
        if let (Some(old), 1, Some(new), 1) = (old, oc, new, nc) {
            output[new] = Some(old);
        }
    }
    output
}

fn predecessors(
    previous: &[isize],
    diagonal: usize,
    distance: usize,
) -> impl Iterator<Item = (isize, usize)> {
    (diagonal < distance)
        .then(|| (previous[diagonal], diagonal))
        .into_iter()
        .chain(diagonal.checked_sub(1).map(|i| (previous[i], i)))
}

fn ordered(n: usize, m: usize, output: &mut [Option<usize>], equal: impl Fn(usize, usize) -> bool) {
    let (n, m) = (n as isize, m as isize);
    if n == 0 || m == 0 {
        return;
    }
    let mut work = MAX_MATCH_WORK;
    let mut trace: Vec<Vec<isize>> = Vec::new();
    for distance in 0..=(n + m) as usize {
        let mut frontier = Vec::with_capacity(distance + 1);
        for diagonal in 0..=distance {
            if work == 0 {
                return;
            }
            work -= 1;
            let k = 2 * diagonal as isize - distance as isize;
            let mut x = if distance == 0 {
                0
            } else {
                predecessors(&trace[distance - 1], diagonal, distance)
                    .filter(|&(old_x, _)| old_x >= 0)
                    .map(|(old_x, index)| old_x + isize::from(index < diagonal))
                    .filter(|&x| x <= n && x - k >= 0 && x - k <= m)
                    .max()
                    .unwrap_or(-1)
            };
            if x < 0 {
                frontier.push(-1);
                continue;
            }
            let mut y = x - k;
            while x < n && y < m {
                if work == 0 {
                    return;
                }
                work -= 1;
                if !equal(x as usize, y as usize) {
                    break;
                }
                x += 1;
                y += 1;
            }
            frontier.push(x);
            if x == n && y == m {
                trace.push(frontier);
                restore(&trace, n, m, output);
                return;
            }
        }
        trace.push(frontier);
    }
}

fn restore(trace: &[Vec<isize>], mut x: isize, mut y: isize, output: &mut [Option<usize>]) {
    for distance in (1..trace.len()).rev() {
        let diagonal = ((x - y + distance as isize) / 2) as usize;
        let prev_y = |old_x: isize, i: usize| old_x - (2 * i as isize - (distance - 1) as isize);
        let (old_x, prev_d) = predecessors(&trace[distance - 1], diagonal, distance)
            .filter(|&(ox, i)| {
                let oy = prev_y(ox, i);
                ox >= 0 && oy >= 0 && ox <= x && oy <= y
            })
            .max_by_key(|&(ox, i)| ox + isize::from(i < diagonal))
            .expect("reachable Myers predecessor");
        let old_y = prev_y(old_x, prev_d);
        let (edge_x, edge_y) = (
            old_x + isize::from(prev_d < diagonal),
            old_y + isize::from(prev_d >= diagonal),
        );
        while x > edge_x && y > edge_y {
            x -= 1;
            y -= 1;
            output[y as usize] = Some(x as usize);
        }
        (x, y) = (old_x, old_y);
    }
    while x > 0 && y > 0 {
        x -= 1;
        y -= 1;
        output[y as usize] = Some(x as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_MATCH_WORK, ordered};
    #[test]
    fn ordered_paths_bound_work_for_wholesale_unrelated_rewrites() {
        let comparisons = std::cell::Cell::new(0usize);
        let mut output = vec![None; 10_000];
        ordered(10_000, output.len(), &mut output, |_, _| {
            comparisons.set(comparisons.get() + 1);
            false
        });
        assert!(comparisons.get() <= MAX_MATCH_WORK);
        assert!(output.iter().all(Option::is_none));
    }
    #[test]
    fn ordered_paths_match_an_independent_lcs_for_all_short_repeated_sequences() {
        let sequences: Vec<Vec<bool>> = (0..=5)
            .flat_map(|len| {
                (0..1usize << len)
                    .map(move |bits| (0..len).map(|index| bits & (1 << index) != 0).collect())
            })
            .collect();
        for from in &sequences {
            for to in &sequences {
                let mut expected = vec![vec![0; to.len() + 1]; from.len() + 1];
                for (i, old) in from.iter().enumerate() {
                    for (j, new) in to.iter().enumerate() {
                        expected[i + 1][j + 1] = if old == new {
                            expected[i][j] + 1
                        } else {
                            expected[i][j + 1].max(expected[i + 1][j])
                        };
                    }
                }
                let mut actual = vec![None; to.len()];
                ordered(from.len(), to.len(), &mut actual, |i, j| from[i] == to[j]);
                let mut previous = None;
                for (j, i) in actual.iter().enumerate() {
                    if let Some(i) = i {
                        assert_eq!(from[*i], to[j]);
                        assert!(previous.is_none_or(|previous| previous < *i));
                        previous = Some(*i);
                    }
                }
                assert_eq!(
                    actual.iter().flatten().count(),
                    expected[from.len()][to.len()],
                    "{from:?} -> {to:?}"
                );
            }
        }
    }
}
