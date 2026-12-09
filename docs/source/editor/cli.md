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

## Find projects and active sessions

`project list` uses the same search as the launcher. By default it includes recent
local projects and projects on configured servers. Use `--server` to query a
specific project server with your saved sign-in.

```console
$ shrimply project list --server http://localhost:27486 --query "Demo"
$ shrimply project sessions list
```

`project sessions list` shows active editing services for the current Shrimply
installation, including sessions for shared projects. Both commands return a `target`
you can pass to `--project` or set as the default in `SHRIMPLY_PROJECT`.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ shrimply project get
$ shrimply clips list
```

Use a local `.shrimp` path for a local project. Explicit project arguments
override the default. In PowerShell, set the variable with
`$env:SHRIMPLY_PROJECT = 'C:\Videos\Demo.shrimp'`.

Set `SHRIMPLY_CLIP` to the clip UUID from `clips list` to reuse it with
commands such as `clips get`, `clips trim`, and `ebi get`. Clip edits
resolve the UUID to a unique presentation in the selected project. An
explicit clip address or ID overrides this default.

```console
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

## Render a project

Render a `.shrimp` project without opening the editor. If the project has an
active session, rendering uses its current snapshot, which can include unsaved
edits.

```console
$ shrimply render --project project.shrimp -o video.mp4
$ shrimply render --help
```

Import [external timelines](import.md) in the editor and save them as
`.shrimp` before rendering. If a project needs frame-grid repair, save the
repaired copy in the editor first. Blender and Manim sources must already be
approved in Shrimply's source trust controls.

## Benchmark playback

Read the rolling Performance view from the open editor with
`shrimply player performance --project project.shrimp`. The JSON response has
one report per attached editor. Each timing includes the average, P95, and P99
over its latest 120 samples, in nanoseconds. The `timing_columns` array names
the fields in each row. Open the project in the editor and render preview frames
to populate `Preview / Frame render`.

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
