# CLI

On desktop, choose **Install** under **Settings → Integrations → Command Line** to add `shrimply` and `ebi` to your `PATH` (reopen your terminal afterward). The `ebi` link runs the [Ebi CLI](../ebi/cli.md) through the same executable.

## Find a command

```console
$ shrimply --help
$ shrimply cli search "trim a clip"
$ shrimply clips trim --help
$ shrimply schema clips trim
```

Use `--project PATH` to select a project and `--dry-run` to preview supported edits.

## Projects and active sessions

```console
$ shrimply project list --server http://localhost:27486 --query "Demo"
$ shrimply project sessions list
```

Both commands return a `target` you can pass to `--project` or set via `SHRIMPLY_PROJECT` (a local `.shrimp` path or `SERVER_URL#PROJECT_UUID`). Set `SHRIMPLY_CLIP` to a clip UUID from `clips list` to avoid repeating the clip target. Explicit flags override environment defaults.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

## Render a project

Render a `.shrimp` project without opening the editor (if an active session exists, rendering uses its current snapshot):

```console
$ shrimply render --project project.shrimp -o video.mp4
$ shrimply render --help
```

Import [external timelines](import.md) and save them as `.shrimp` in the editor first. Blender and Manim sources must already be approved in **Settings → Trusted Sources**.

## Benchmark playback

- `shrimply player performance --project project.shrimp` reads rolling average/P95/P99 timings (in nanoseconds) from an open editor session.
- `shrimply player benchmark --project project.shrimp --frames 120` runs headless cold and warm passes on the native preview worker and reports throughput, latencies, and per-stage profiling.
