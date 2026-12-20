//! Pure decisions shared by the transaction writer and the Verus target.
//! Revision numbers are project-wide. Depth counts snapshots on one ancestry path.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

pub enum Publication {
    Existing(u64),
    Conflict,
    Exhausted,
    Append {
        parent: u64,
        revision: u64,
        depth: u64,
    },
}

#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures
        match result {
            Publication::Existing(r) => match receipt {
                Some(previous) => r == previous,
                None => !changed && head == base && r == head,
            },
            Publication::Conflict => receipt.is_none() && head != base,
            Publication::Exhausted => receipt.is_none() && head == base && changed &&
                (last >= i64::MAX as u64 || depth >= i64::MAX as u64 || last < head),
            Publication::Append { parent, revision, depth: next } =>
                receipt.is_none() && changed && base == head && parent == base &&
                revision == last + 1 && parent < revision && revision <= i64::MAX as u64 &&
                next == depth + 1 && next <= i64::MAX as u64,
        },
))]
pub fn publication(
    receipt: Option<u64>,
    head: u64,
    base: u64,
    last: u64,
    depth: u64,
    changed: bool,
) -> Publication {
    if let Some(previous) = receipt {
        Publication::Existing(previous)
    } else if head != base {
        Publication::Conflict
    } else if !changed {
        Publication::Existing(head)
    } else if last >= i64::MAX as u64 || depth >= i64::MAX as u64 || last < head {
        Publication::Exhausted
    } else {
        Publication::Append {
            parent: head,
            revision: last + 1,
            depth: depth + 1,
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures
        match result {
            Some(count) => start < end && count == end - start,
            None => start >= end,
        },
))]
pub fn group_size(start: u64, end: u64) -> Option<u64> {
    if start < end { Some(end - start) } else { None }
}

#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures result == (start < depth && depth <= end),
))]
pub fn contains(start: u64, end: u64, depth: u64) -> bool {
    start < depth && depth <= end
}

#[cfg(verus_keep_ghost)]
verus! {
    // The same equivalence read backwards proves removal. Applying it to each
    // split preserves the partition for any number of retrospective tags.
    proof fn tag_partition(start: u64, split: u64, end: u64, depth: u64)
        requires start < split, split < end,
        ensures
            (start < depth && depth <= end) <==>
                ((start < depth && depth <= split) || (split < depth && depth <= end)),
            !((start < depth && depth <= split) && (split < depth && depth <= end)),
            end - start == (split - start) + (end - split),
    {}
}
