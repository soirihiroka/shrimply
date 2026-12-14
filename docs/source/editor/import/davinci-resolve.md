# DaVinci Resolve

Open a DaVinci Resolve project (`.drp`, exported from the Project Manager) or
timeline (`.drt`, exported from the selected timeline). For alternative timeline
exports from Resolve, Shrimply also accepts
[OpenTimelineIO](otio.md) (`.otio`),
[Final Cut Pro XML](final-cut-pro.md) (`.fcpxml`), and
[legacy Final Cut Pro 7 XML](premiere.md) (`.xml`). See
[Import](../import.md#media-handling-on-import) for MKV and WebM handling.

Only the **Supported** and **Approximate** rows below are converted; everything
else is omitted.

| DaVinci Resolve feature | Status | What you get |
| --- | --- | --- |
| Timeline selection | Approximate | Uses the active timeline when identified, or the first timeline otherwise. Export individual `.drt` files to import other timelines. |
| Project name, frame rate, and canvas size | Supported | Taken from the timeline (project name falls back to the Resolve project name). |
| Video and audio tracks | Supported | Imported in order. |
| Track flags (visibility, mute, lock, routing) | Not imported | Omitted. |
| Clips, cut positions, gaps, and source trims | Supported | Positions relative to timeline start, source trims, stream index, and media frame rate are preserved. |
| Overlapping clips | Approximate | Moved onto adjacent tracks. |
| File-backed media references | Supported | Local paths are resolved and offline files keep their paths for relinking. Clips without a file-backed source are skipped. |
| Compound clips and nested timelines | Approximate | Become folded sequences. Nested timelines with a different frame rate or canvas size are conformed to the enclosing project; clips shorter than one output frame after conforming are skipped. |
| Retiming and speed changes | Not imported | Omitted; clips play at normal speed. |
| Transitions and non-clip timeline items | Not imported | Omitted. |
| Effects, Fusion titles and compositions, and color grades | Not imported | Omitted. |
| Subtitles | Not imported | Omitted. |
| Clip markers | Not imported | Omitted. |
| Fairlight audio effects and routing | Not imported | Omitted. |
