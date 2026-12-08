# How It Works

The project server is a Rust service (`shrimply-project-server`) that hosts
shared Shrimply projects, version history, content-addressed media, and live
collaboration sessions.

## Transport, discovery, and storage

Clients talk to the server over **gRPC on HTTP/2** (protocol 6, default port
`27486`):

- **`GET /v1`** reports the server's protocol version, build version, build
  revision (`git_hash` when set), and name for compatibility checks before
  sign-in.
- **LAN discovery** advertises `_shrimply._tcp.local.` via DNS-SD on
  non-loopback listen addresses (unless disabled with
  `SHRIMPLY_PROJECT_SERVER_DISCOVERY=0`) so nearby servers appear automatically
  in **Settings → Servers → Project Servers**.
- **gRPC services** expose `ProjectSignIn` (session token auth),
  `ProjectService` (catalog, revisions, sync, blob transfer, waveforms, and
  live sessions), and optional `ProjectMaintenance` (staged remote upgrades).
- **Storage layout** keeps project metadata, revision history, and embedded
  text files in a single SQLite database, while binary media lives beside it in
  one `<database>.blobs/<sha256>` file per unique digest, shared across
  projects on that server.

## Media blobs and waveforms

Media assets are stored by SHA-256 digest. Identical bytes share one blob across
the server. The server tracks which projects own each blob.
The first successful upload sets its canonical display name from the filename
stem. Projects can rename their own Media Bin entries.

- Uploads stream in resumable chunks (`UploadProgress` / `UploadBlob`, 4 MiB
  upload chunks, 1 MiB gRPC transfer chunks) and downloads support byte-range
  reads (`ReadBlob`).
- The server probes shared media and keeps source properties such as audio and
  video duration with the digest.
- The editor requests waveform peaks when it needs them for the timeline. On
  a cache miss, its local editing service generates the peaks and uploads
  them for other editors to reuse. The local editing service also uploads
  waveforms after shared live audio recordings finish.
- Range reads use the editor's local cache. **Clear cache** removes downloaded
  project media and Ebi downloads from the device.

## Shared projects

Choose your [project server](install.md) under **Location** when creating a
project, or open existing shared projects from the launcher. Each collaborator
keeps their own playhead and selection, while short-lived presence updates
report active editors and devices.

### Saving and collaboration

The editor opens projects directly by server and project UUID and keeps the
current revision in memory. Edits require a server connection. The server
acknowledges a revision after all its referenced media is present, and the
editor shows connection and save errors beside the project name.
Non-overlapping edits can merge onto the latest revision.

Use **Save As** to create a local `.shrimp` file and an adjacent `.media` folder
with the copied media and embedded project text. Move both together. Render
Blender and Manim sources to media before importing them into a shared project.

### Live streaming and remote recording

The server acts as a stateful SFU (`LiveHub`) for shared live capture and
remote recording across connected hosts. Editors register their available
capture devices (`RegisterNode`), announce live sources (`AnnounceLive`), and
stream encoded video/audio frames (`PublishLive` / `SubscribeLive`, including
optional compressed alpha masks) only when a subscriber needs them.

## Version history

The server stores a revision for each published project edit, including changes
to embedded text files. Upgrade Shrimply and the project server together. Use
a server URL followed by `#` and the project UUID as the CLI project target:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Run `restore` without `--dry-run` to publish the selected revision as a new
head. The `--expected-head` option rejects the restore if
new edits arrived while you inspected an older revision.

## Project text files

Projects can embed scripts, configuration, and text data under case-sensitive
paths such as `scenes/title.ebi` (up to 512 files, 256 KiB per file, and 2 MiB
of text total). Writes check the digest returned by a previous read so
concurrent collaborators editing files, the timeline, or recordings do not
silently clobber each other. The server rejects stale file edits.

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Project-owned Ebi scripts resolve relative imports and text data inside the
embedded file tree. Store binary media through the normal project media
workflow. Use `shrimply schema edit apply` to save files and attach a scene in
one edit. When a shared Ebi script reads an HTTP resource for the first time,
one editor fetches it and uploads it to the project server. The project pins
those bytes for every Ebi session on that project. A new versioned URL can
reference new bytes.
