# CLI

On desktop, choose **Install** under **Settings → Integrations → Command Line**
to add `shrimply` to your PATH. Reopen your terminal to pick up the change.

## Find a command

```console
$ shrimply --help
$ shrimply cli search "trim a clip"
$ shrimply clips trim --help
$ shrimply schema clips trim
```

Use `--project PATH` to select a project and `--dry-run` to preview supported edits.

## Render a project

Render a `.shrimp` project without opening the editor. If the project has an
active session, rendering uses its current snapshot, which can include unsaved
edits.

```console
$ shrimply render --project project.shrimp -o video.mp4
$ shrimply render --help
```

Import OpenTimelineIO and Kdenlive timelines in the editor and save them as
`.shrimp` before rendering. If a project needs frame-grid repair, save the
repaired copy in the editor first. Blender and Manim sources must already be
approved in Shrimply's source trust controls.
