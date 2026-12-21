//! Pure decisions shared by the transaction writer and the Verus target.
//! Revision numbers are project-wide. Depth counts snapshots on one ancestry path.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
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

// Exclusive cursors include the previous page's *last* entry only on the
// previous page. Group pages emit the head separately, even if tagged.
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures
        match result {
            Some(r) => r <= head && (!grouped || r < head)
                && (before.is_none() || r < before.unwrap())
                && (r == head || (grouped && r + 1 == head)
                    || (before.is_some() && r + 1 == before.unwrap())),
            None => before == Some(0u64) || (grouped && head == 0),
        },
))]
pub fn upper_bound(head: u64, before: Option<u64>, grouped: bool) -> Option<u64> {
    let limit = if grouped {
        if head == 0 {
            return None;
        }
        head - 1
    } else {
        head
    };
    match before {
        Some(0) => None,
        Some(r) if r <= limit => Some(r - 1),
        _ => Some(limit),
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    // A successful publication has a fresh ID and one predecessor. Inserting
    // that edge and moving one head preserves every existing edge and sibling.
    proof fn append_isolated(
        parents: Map<int, int>, heads: Map<int,int>, branch:int, parent:int, revision:int
    )
        requires
            !parents.dom().contains(revision),
            parent < revision,
            forall |i: int| parents.dom().contains(i) ==> parents[i] < i,
        ensures
            forall |i: int| parents.dom().contains(i) ==>
                parents.insert(revision,parent)[i] == parents[i],
            forall |i: int| parents.insert(revision,parent).dom().contains(i) ==>
                parents.insert(revision,parent)[i] < i,
            heads.insert(branch,revision)[branch] == revision,
            forall |b:int| heads.dom().contains(b) && b != branch ==>
                heads.insert(branch,revision)[b] == heads[b],
    {}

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
