# CLI

On desktop, choose **Install** under **Settings → Integrations → Command Line**
to add `shrimply` and `ebi` to your PATH. Choose **Overwrite** to update an
existing CLI installation, then reopen your terminal. The `ebi` link runs
the [Ebi CLI](../ebi/cli.md) through the same Shrimply executable.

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

## Benchmark playback

```console
$ shrimply player benchmark --project project.shrimp --frames 120
```

The benchmark opens the saved project or its local shared workspace and measures
the native preview worker from the start of the timeline. It runs a cold pass
followed by a warm pass and reports completed frames per second, startup and frame latencies in
nanoseconds, and per-stage profiling. Blank outputs that required no GPU frame
are counted in `cleared_frames`. Frame rates are exact fractions. The
benchmark runs headless and measures unpaced rendering throughput. Actual
on-screen playback also depends on display refresh and editor presentation.
