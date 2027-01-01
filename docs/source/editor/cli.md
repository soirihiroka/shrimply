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

Both commands return a `target` you can pass to `--project` or set via `SHRIMPLY_PROJECT` (a local `.shrimplydb` path or `SERVER_URL#PROJECT_UUID`). Set `SHRIMPLY_CLIP` to a clip UUID from `clips list` to avoid repeating the clip target. Explicit flags override environment defaults.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

For a new desktop project, choose an unused database path. Open an existing
`.shrimp` snapshot to import a fresh copy. Omit `--destination` to use an
unused filename next to the snapshot.

```console
$ shrimply --project demo.shrimplydb project create --name Demo
$ shrimply --project demo.shrimplydb project export --destination demo.shrimp
$ shrimply --project demo.shrimp project open --destination review.shrimplydb
$ shrimply --project review.shrimplydb project history list --grouped
$ shrimply --project review.shrimplydb project history checkout --revision 0
```

Use the returned `target` as the next `--project` argument to edit that
checkout. A bare database path follows the default branch. Local and shared
projects use the same [history commands](../servers/project-server.md#cli-version-history).

## Render a project

Render a `.shrimplydb` project without opening the editor (if an active session exists, rendering uses its current snapshot):

```console
$ shrimply render --project project.shrimplydb -o video.mp4
$ shrimply render --help
```

Import [external timelines](interchange.md) and save them as `.shrimplydb` in the editor first. Blender and Manim sources must already be approved in **Settings → Trusted Sources**.

## Benchmark playback

- `shrimply player performance --project project.shrimplydb` reads rolling average/P95/P99 timings (in nanoseconds) from an open editor session.
- `shrimply player benchmark --project project.shrimplydb --frames 120` measures the preview worker alone. It reports throughput, latencies, and per-stage profiling. Add `--replays 1` for a first playback and one repeat at the project frame rate before the throughput passes. Use `--preview-extent '[1280,720]'` to set the worker's preview bounds.
- `shrimply player benchmark --project project.shrimplydb --editor --frames 120 --replays 1` opens a separate editor window, plays the first 120 frames twice, then closes the window and reports the result. The editor uses its actual preview size.

Both benchmark modes read the saved project. Use `--dry-run` to validate the request without starting playback and `--if-revision REVISION` to require a specific content revision.

Keep the benchmark window visible and leave the transport and window size unchanged. Editor mode requires a local database or a shared project. The editor plays with its usual audio, timeline and preview settings. A run reports the requested preview bounds in pixels and the texture dimensions of each presented picture. Unbounded preview rendering has a null extent.

Each entry in `presentations` corresponds to one scheduled project frame. It records the request, worker completion and window presentation times relative to playback start. Presentation means the editor submitted the window buffer to the compositor. This does not measure physical display scanout.

- `latency_ns` measures from the scheduled frame boundary on the playback clock to presentation, with the actual request duration as a lower bound.
- `missed_frames` includes late, skipped and unpresented frames. `max_consecutive_misses` gives the longest run.
- `p95_ns` ranks the whole pass. A missing presentation ranks after every measured latency. If that puts the 95th percentile among missing frames, the result is null.
- `p95_delivery_interval_ns` measures gaps between successive presented pictures. The timing rows in `profile` cover only the most recent samples.
