# How It Works

The project server is a Rust service (`shrimply-project-server`) that hosts
shared Shrimply projects, version history, content-addressed media, and live
collaboration sessions.

## Transport, discovery, and storage

Clients talk to the server over **gRPC on HTTP/2** (protocol 5, default port
`27486`):

- **`GET /v1`** reports the server's protocol version, build version, and name
  for compatibility checks before sign-in.
- **LAN discovery** advertises `_shrimply._tcp.local.` via DNS-SD so nearby
  servers appear automatically in **Settings → Servers → Project Servers**.
- **gRPC services** expose `ProjectSignIn` (session token auth),
  `ProjectService` (catalog, revisions, sync, blob transfer, waveforms, and
  live sessions), and optional `ProjectMaintenance` (staged remote upgrades).
- **Storage layout** keeps project metadata, revision history, and embedded
  text files in a single SQLite database, while binary media lives beside it in
  a `.media/<project-uuid>/<sha256>` directory.

## Media blobs and waveforms

Media assets are content-addressed by SHA-256 digest so identical files are
stored once per project:

- Uploads stream in resumable chunks (`UploadProgress` / `UploadBlob`, 4 MiB
  upload chunks, 1 MiB gRPC transfer chunks) and downloads support byte-range
  reads (`ReadBlob`).
- Audio waveforms can be computed and streamed directly from the server
  (`Waveforms`) so collaborators do not have to download full audio files
  before seeing timeline previews.

## Shared projects

Choose your [project server](install.md) under **Location** when creating a
project, or open existing shared projects from the launcher. Each collaborator
keeps their own playhead and selection, while short-lived presence updates
report active editors and devices.

### Offline drafts and sync

Shared projects keep a local draft workspace and synchronize on reconnect.
Each published edit declares a `base_revision` and an idempotent operation
digest:

- Non-overlapping edits merge onto the latest revision.
- Conflicting edits are rejected with the current head revision and preserved
  locally in a recovery checkpoint so work is never silently overwritten.
- Use **Save As** to export a standalone local copy with its media and embedded
  project text files. Render Blender and Manim sources to media before
  importing them into a shared project.

### Live streaming and remote recording

The server acts as a stateful SFU (`LiveHub`) for shared live capture and
remote recording across connected hosts. Editors register their available
capture devices (`RegisterNode`), announce live sources (`AnnounceLive`), and
stream encoded video/audio frames (`PublishLive` / `SubscribeLive`, including
optional compressed alpha masks) only when a subscriber needs them.

## Version history

The server stores a revision for each published project edit, including changes
to embedded text files. Upgrade Shrimply and the project server together. Use
the registered local workspace as the CLI project target:

```sh
shrimply --project film.shrimp project history list
shrimply --project film.shrimp project history diff --from 8 --to 12
shrimply --project film.shrimp project history name --revision 12 --name 'Review cut'
shrimply --project film.shrimp --dry-run project history restore --revision 8 --expected-head 12
```

Run `restore` without `--dry-run` to publish the selected revision as a new
head. Synchronize pending edits first; `--expected-head` rejects the restore if
new edits arrived while you inspected an older revision.

## Project text files

Projects can embed scripts, configuration, and text data under case-sensitive
paths such as `scenes/title.ebi` (up to 512 files, 256 KiB per file, and 2 MiB
of text total). Writes check the digest returned by a previous read so
concurrent collaborators editing files, the timeline, or recordings do not
silently clobber each other; stale file edits go to recovery on conflict.

```sh
shrimply --project film.shrimp project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project film.shrimp ebi check-file --path scenes/title.ebi
shrimply --project film.shrimp ebi insert --path scenes/title.ebi --frame 0
shrimply --project film.shrimp project files read --path scenes/title.ebi
```

Project-owned Ebi scripts resolve relative imports and text data inside the
embedded file tree. Store binary media through the normal project media
workflow. Use `shrimply schema edit apply` to save files and attach a scene in
one edit.
