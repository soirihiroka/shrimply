# Project Server

Host shared Shrimply projects, revision history, synced media, and live capture
sessions on a local or remote machine (default port `27486`).

## Run with Docker Compose

Create `project-server.env` with credentials (this account accesses all projects
on the server):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Save `compose.yaml` beside `project-server.env` and start the container with
`docker compose up -d`:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:tumbleweed
    restart: unless-stopped
    env_file:
      - project-server.env
    ports:
      - "127.0.0.1:27486:27486"
    volumes:
      - shrimply-projects:/data

volumes:
  shrimply-projects:
```

This binds to `127.0.0.1:27486` for local access or a reverse proxy. For direct
LAN access with automatic DNS-SD discovery, replace `ports` with
`network_mode: host` and set `SHRIMPLY_PROJECT_SERVER_NAME` so Docker does not
advertise the container ID.

## Connect Shrimply

1. Open **Settings → Servers → Project Servers**, add the server URL (such as
   `http://127.0.0.1:27486`), and sign in, or run `shrimply project login` from
   the [CLI](../editor/cli.md). Bare hostnames try HTTPS first, then HTTP on
   port `27486`.
2. Choose the server under **Location** when creating a new project, or open an
   existing shared project from the launcher.

Behind a reverse proxy, terminate HTTPS and forward `GET /v1`,
`/shrimply.project.v4.ProjectSignIn/*`, and
`/shrimply.project.v4.ProjectService/*` over cleartext HTTP/2, stripping any URL
path prefix.

## Shared projects and version history

Desktop databases and shared projects use the same history graph.
Open **Project Settings → History** in the editor or **Properties → History**
in the launcher. The graph shows all branches, newest revision first. Each
dot is a revision. Follow a colored line down to see where a branch started.
**HEAD** marks the open branch and a star marks the default branch.

Select a revision to see its description and changes since its parent below
the graph. Each edited property shows the old and new values together, for
example **Canvas width** 1920 → 1080. Select a branch or checkpoint in the
sidebar to jump to it. Right-click a row or open the **⋮** menu to work with
that revision. **Compare From Here** uses the selected revision as the
starting point until you stop comparing.

Use the arrows to expand or collapse edits. A fork point stays visible even
when its group is collapsed. The graph shows inherited edits once, on the
branch where they were made.

- **Preview** opens a read-only copy in a separate desktop window.
- **Check Out** opens an editable copy of any revision. The first change you
  save creates a branch at that revision. Closing without editing
  leaves no new branch.
- Select a revision to open its branch, rename it or **Make Default**.
  Changing the default affects
  future opens. Editors already working on a branch stay there.
- **Create Checkpoint…** gives a revision a title and optional description.
  A checkpoint groups every edit since the previous checkpoint, including
  collaborators’ work. Later edits form a group at the branch tip. Expand any
  group to compare, check out or create a checkpoint on an individual edit.
  Expansion is local to your view.
- A checkpoint appears on every branch that includes its revision.
  For example, adding a checkpoint at revision 20 between checkpoints at
  revisions 10 and 30 splits the group into 11–20 and 21–30 on a linear
  history. Removing it rejoins the groups. Every revision stays available.

Collaborators on one branch keep independent playheads and selections.
Shrimply automatically applies compatible edits to the latest revision.
If concurrent edits conflict, **Save as New Branch** preserves your draft
on a separate branch and opens it. **Reload Branch** asks for confirmation
before replacing your draft with the shared version. Active editing requires
a server connection. Each revision has at most one parent. There is no
cross-branch merge.

- **Save As…** saves the current shared revision as a new local
  `.shrimplydb` project or a `.shrimp` snapshot. Server history stays on the
  server. Keep the adjacent `.media` folder with the saved file.
- [Blender](../editor/integrations/blender.md) and
  [Manim](../editor/integrations/manim.md) scenes are supported in local desktop
  projects only—they run external local tools and rely on local imports or
  external assets that are not bundled on the server. Render them to media files
  before adding them to a shared project.
- **Settings → Cache → Clear** removes locally downloaded media
  and pinned remote Ebi assets without affecting server storage.

### CLI version history

Upgrade Shrimply and the project server together. Address a shared project in
the CLI with `SERVER_URL#PROJECT_UUID` to follow its current default branch.

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history branches
shrimply --project "$shared_project" project history list --grouped
shrimply --project "$shared_project" project history checkout --revision 8
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history checkpoint --revision 12 --name 'Review cut' --description 'Trimmed the opening scene'
shrimply --project "$shared_project" --dry-run project history remove-checkpoint --revision 12
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Use the returned `target` from `checkout` or `branches` as the next
`--project` argument to stay on that branch. A checkout creates a fresh
target each time. Reuse the same target to continue editing it.
Use `project history rename-branch --branch UUID --name NAME` and
`project history make-default --branch UUID` with the branch ID from
`branches`. Omit `--grouped` to list every edit.

Omit `--dry-run` on `restore` to publish the restored revision as a new head
(`--expected-head` aborts if newer edits landed in the meantime).

### Embedded project text files

Projects can embed scripts and text data under case-sensitive paths:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Embedded Ebi scripts resolve relative imports inside the project file tree, and
remote HTTP assets fetched by a shared Ebi script are pinned on the server for
all collaborators.

## Storage, configuration, and upgrades

The container stores `/data/projects.sqlite` alongside
`/data/projects.sqlite.blobs/`. To bind-mount host directories instead of a
named volume, make them writable by UID/GID `10001` (for example,
`sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) and mount at
`/data`. Stop the server before backing up or moving both paths together.

Upgrade the editor and server together for project protocol 7. Back up both
paths before the first start. The upgrade places existing revisions on
**Main**, preserves their IDs and turns existing version names into checkpoints.
To roll back, restore the pre-upgrade database and blobs together.

### Environment variables and CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

`LISTEN_ADDRESS` defaults to `0.0.0.0:27486`; `DATABASE_PATH` defaults to
`/data/projects.sqlite` in Docker (`--version` and `--build-info` print version
metadata and exit).

| Variable | Required | Default | Description |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Yes | None | Sign-in username (non-empty, no `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Yes | None | Sign-in password (non-empty). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | No | Hostname | Display name for catalog and LAN discovery (max 80 chars). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | No | On (non-loopback) | Set to `0` to disable LAN DNS-SD (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | No | Off | Unix socket path from `packaging/project-server-maintenance.py` for remote restart/upgrade. |
| `SHRIMPLY_BUILD_GIT_HASH` | No | None | 40-char commit SHA required for remote maintenance verification. |

### Remote restart and upgrade

On a Linux Docker Compose host, run the maintenance manager beside Compose:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Bind-mount `./project-server-maintenance:/maintenance` into the container (mount
the directory, not the socket file itself), set
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock`, and
forward `/shrimply.project.maintenance.v1.ProjectMaintenance/*` if using a
reverse proxy.

| Option | Default | Description |
| --- | --- | --- |
| `--compose-file` | Required | Path to `compose.yaml`. |
| `--socket` | Required | Host path for the Unix socket. |
| `--service` | `shrimply-project-server` | Compose service name. |
| `--server-uid` | `10001` | Host UID allowed to connect to the socket. |
| `--pull` | Off | Poll registry every 5 min for upgrades (otherwise checks local image every 15 s for restarts). |
