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
- A checkpoint names a revision for everyone. For consecutive checkpoint depths
  `a < b`, the group covers `(a, b]`. An unnamed branch head forms the recent
  group. Group queries read indexed checkpoint rows and walk fork points. Raw pages
  use the same branch segments and a lower depth bound. Adding or removing
  a checkpoint updates one row. Naming an ancestor affects every descendant path.
- Existing projects retain revision numbers, object roots and named versions.
  Main starts at the first recorded snapshot even for a partial import.
  A bare CLI project URL resolves the current default. Internal Main sessions
  retain the old path so existing file sync and recovery data remain usable.

## Local databases

A native `.shrimplydb` file holds one project in Turso. The desktop editing
service and project server both use `core/crates/project-protocol/src/history.rs`
for object storage, revision allocation, branch updates and graph queries.
`projects` holds the project ID, format, revision counter and default branch.
`project_branches` holds heads and fork points. `project_revisions` stores
parent links, edit labels, timestamps, checkpoint titles and descriptions, and root digests.
`project_objects` stores content-addressed MessagePack pages. Local media
paths resolve from the database directory. The original media stays external.

The local service pins each session to a branch, serializes its edits and
compares the previous head inside the write transaction. The CLI suffix after
`#` identifies that session. All branches use the same physical database.
The legacy `.shrimp` header and MessagePack codec remain the snapshot format.
An import creates revision zero in a fresh database.

## Verification

The standalone target `make project-server-verify VERUS=/path/to/verus` checks
the production functions in `core/crates/project-protocol/src/lineage.rs`. It uses the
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

### Hosted comparison on 2026-12-20

Each cell shows [the original server](https://github.com/soirihiroka/shrimply/actions/runs/50614657705)
→ [branch history with patch sync](https://github.com/soirihiroka/shrimply/actions/runs/50617223129).
Both runs used the release container on a hosted runner and local gRPC.
The runs used separate machines. These short, intentionally contentious bursts
show payload and retry behavior. They do not predict absolute production latency.

| Document | Clients | Accepted edits/s | p95 edit ms | p99 edit ms | Mean payload bytes/edit | First checkout ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 16,789 B | 1 | 332 → 644 | 25.59 → 1.68 | 40.65 → 2.02 | 16,781 → 105 | 0.96 → 0.85 |
| 16,789 B | 4 | 446 → 578 | 4.89 → 2.80 | 205.38 → 165.95 | 50,554 → 572 | 0.81 → 0.71 |
| 16,789 B | 8 | 251 → 487 | 10.64 → 3.05 | 687.00 → 392.46 | 98,591 → 1,231 | 0.66 → 0.74 |
| 264,043 B | 1 | 359 → 362 | 5.49 → 3.09 | 7.79 → 3.40 | 264,035 → 105 | 2.84 → 4.67 |
| 264,043 B | 4 | 164 → 332 | 23.85 → 4.75 | 630.38 → 270.84 | 838,312 → 441 | 3.04 → 2.98 |
| 264,043 B | 8 | 140 → 223 | 23.75 → 9.71 | 1,452.31 → 871.22 | 1,544,607 → 1,585 | 2.91 → 2.78 |

The large single-client run showed nearly unchanged throughput and a slower
first checkout. At four and eight clients, catch-up traffic fell sharply
and throughput increased. Same-field contention still has a long tail.
The checkout column measures the first read of revision zero after each
burst, with caches warm. It excludes rendering and media downloads.
