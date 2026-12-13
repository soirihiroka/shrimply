# How It Works

`shrimply-project-server` hosts shared Shrimply projects, revision history, content-addressed media, and live capture sessions over gRPC on HTTP/2 (protocol 6, default port `27486`).

- **`GET /v1`** reports protocol version, build version, Git revision, and server name for compatibility checks before sign-in.
- **LAN discovery** advertises `_shrimply._tcp.local.` via DNS-SD on non-loopback addresses unless `SHRIMPLY_PROJECT_SERVER_DISCOVERY=0`.
- **Storage** keeps metadata, revisions, and embedded text files in one SQLite database, and deduplicated binary media in `<database>.blobs/<sha256>` (resumable chunked uploads, byte-range reads, shared waveform peaks). **Clear cache** removes local downloaded media and Ebi assets.

## Shared projects

Select your [project server](install.md) under **Location** when creating a project, or open an existing shared project from the launcher. Collaborators keep independent playheads and selections; non-overlapping edits merge onto the latest revision, while active edits require a server connection.

Use **Save As** to export a local `.shrimp` file and adjacent `.media` folder (move both together). Render Blender and Manim sources to media before importing them into a shared project. The server also relays shared live capture streams and remote recordings across connected hosts on demand.

## Version history

Each published edit creates a revision. Upgrade Shrimply and the project server together. Address a shared project in the CLI with `SERVER_URL#PROJECT_UUID`:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Drop `--dry-run` to publish the restored revision as a new head (`--expected-head` rejects the restore if newer edits arrived).

## Project text files

Projects can embed scripts and text data under case-sensitive paths (up to 512 files, 256 KiB each, 2 MiB total). Digest checks prevent stale writes from clobbering concurrent edits:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Embedded Ebi scripts resolve relative imports inside the project file tree; remote HTTP assets fetched by a shared Ebi script are pinned on the server for all collaborators.
