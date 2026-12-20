# Shared history

## Why a tree of snapshots

A frequently edited project has two different costs. Small edits must be cheap
to publish, and a checkout must be able to jump directly to an arbitrary old
revision. The design borrows the snapshot and reference model from
[Git objects](https://git-scm.com/book/en/v2/Git-Internals-Git-Objects).
A project owns immutable content-addressed objects. Each revision stores one
root digest. Updating a field copies the path to the root and shares existing
subtrees. Collections use pages of 64 entries. An equal-length change can skip
unchanged pages. Reordering or inserting items can dirty several pages.

[Git packfiles](https://git-scm.com/book/en/v2/Git-Internals-Packfiles) and
[Fossil deltas](https://www.fossil-scm.org/home/doc/trunk/www/delta_format.wiki)
illustrate how to compress similar versions. A persistent chain of patches
would need checkpoints or a replay bound for predictable historical reads.
Shrimply uses short-lived patches for network transfer. Loading a revision
depends on its object tree and document size, independent of its age.

A revision has at most one parent. A merge DAG could represent combined
branches, but it would require decisions about conflicting media, clip
ordering and which ancestry to group. The current editor supports concurrent
changes on one branch through the existing field preconditions in
`ProjectChanges`. Incompatible changes require a separate branch or a reload.

## Publication and reads

- Revision IDs increase across the project. Branches can have gaps. Each
  branch points to a head, and its immutable fork revision identifies the
  start of the inherited history. A pending checkout has a fresh branch UUID
  and no persistent branch row. Its first content-changing publish creates
  the row and advances it in one transaction.
- The client submits a patch for small changes and can send a full document
  for large changes. The server validates the candidate and prepares objects
  outside the writer transaction. It rechecks the head before appending,
  records an operation receipt for retries and changes only the named head.
  Shared media is referenced by digest. Concurrent writes still serialize
  at the store and validation can still traverse the document.
- A stale client fetches missing patches and tries to reapply its edit. Each
  active branch caches up to 64 patches or 1 MiB, whichever limit comes first.
  A cache miss, restart or full-document publication can require a complete
  snapshot. Presence and live controls use branch IDs. Media belongs to the
  project and file sync uses the pinned session path.
- A tag is shared metadata on a revision. For consecutive tagged depths
  `a < b`, the group covers `(a, b]`. A final untagged head forms the recent
  group. Group queries read indexed tag rows and walk fork points. Raw pages
  use the same branch segments and a lower depth bound. Adding or removing
  a tag updates one row. Tagging an ancestor affects every descendant path.
- Existing projects retain revision numbers, object roots and named versions.
  Main starts at the first recorded snapshot even for a partial import.
  A bare CLI project URL resolves the current default. Internal Main sessions
  retain the old path so existing file sync and recovery data remain usable.

## Verification

The standalone target `make project-server-verify VERUS=/path/to/verus` checks
the production functions in `crates/server/src/lineage.rs`. It uses the
[Verus executable specifications](https://verus-lang.github.io/verus/guide/exec_attr.html)
approach discussed in [Anthropic’s verification study](https://www.anthropic.com/research/formal-verification).
The normal build needs no Verus installation. The isolated workflow pins the
release and checks its archive digest.

Verus checks publication outcomes, group size and cursor arithmetic on Rust
code. It also proves that splitting a depth interval partitions the edits and
that adding a fresh parent edge and moving one head preserves other heads
and existing edges in a mathematical map model. Database behavior, the link
between SQL and the model, patch application, networking and UI are outside
the proof.

The hosted checks run migration and protocol checks through
the repository test and smoke targets. The burst benchmark uses 1, 4 and 8
concurrent clients, 40 accepted renames per client, and 8 or 128 embedded
2 KiB files. All clients compete on the same field, deliberately exercising
stale heads. The benchmark starts a fresh rename after each rejection.
Interactive clients preserve conflicting drafts for a user decision.
Reported payload bytes cover the submitted document or patch and catch-up
payload, excluding transport headers. The database and WAL size difference
can be negative after checkpointing and does not measure per-edit allocation.
