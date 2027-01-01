# DaVinci Resolve

Shrimply imports native DaVinci Resolve projects (`.drp`, exported from the
Project Manager) and timelines (`.drt`, exported from the selected timeline).
For broader effect, marker, and speed fidelity—or to export edits back to
DaVinci Resolve—use [OpenTimelineIO](otio.md) (`.otio`),
[Final Cut Pro XML](final-cut-pro.md) (`.fcpxml`),
[Final Cut Pro 7 XML](premiere.md) (`.xml`), or
[CMX 3600 EDL](edl.md) (`.edl`). See
[Timeline Interchange](../interchange.md#media-handling) for media path and
MKV/WebM handling.

## Import (`.drp` / `.drt`)

Only the **Supported** and **Approximate** rows below are converted; everything
else is omitted.

| DaVinci Resolve feature | Status | What you get |
| --- | --- | --- |
| Timeline selection | Approximate | Uses the active timeline when identified, or the first timeline otherwise. Export individual `.drt` files to import other timelines. |
| Project name, frame rate, and canvas size | Supported | Taken from the timeline (project name falls back to the Resolve project name). |
| Video and audio tracks | Supported | Imported in order. |
| Track flags (visibility, mute, lock, routing) | Not imported | Omitted. |
| Clips, cut positions, gaps, trims, and clip enablement | Supported | Positions relative to timeline start, source trims, stream index, media frame rate, and clip enabled state are preserved. |
| Overlapping clips | Approximate | Moved onto adjacent tracks. |
| File-backed media references | Supported | Local paths are resolved and offline files keep their paths for relinking. Clips without a file-backed source are skipped. |
| Compound clips and nested timelines | Approximate | Become folded sequences. Nested timelines with a different frame rate or canvas size are conformed to the enclosing project; clips shorter than one output frame after conforming are skipped. |
| Transitions (`Sm2TiTransition`) | Approximate | Video and audio transitions between touching clips become matching Shrimply cut transitions; edge transitions become intro or outro fades. |
| Subtitles (`SubtitleTrackVec`) | Approximate | Plain-text subtitle items import as Shrimply captions with default styling; unreadable subtitle items are skipped. |
| Retiming and speed changes | Not imported | Omitted; clips play at normal speed. Export `.otio` or `.fcpxml` from Resolve to transfer speed changes. |
| Effects, Fusion titles and compositions, and color grades | Not imported | Omitted. |
| Clip markers | Not imported | Omitted. Export `.otio`, `.fcpxml`, or `.xml` from Resolve to transfer markers. |
| Fairlight audio effects and routing | Not imported | Omitted. |

## Export to DaVinci Resolve

Shrimply does not write native `.drp` or `.drt` databases. To send a Shrimply
timeline to DaVinci Resolve, export one of Resolve's supported interchange
formats under **Export → File type**:

- **[Final Cut Pro XML](final-cut-pro.md)** (`.fcpxml`) — Best overall fidelity
  for keyframes, transform, crop, blend modes, retiming, titles, captions, and
  common effects.
- **[Final Cut Pro 7 XML](premiere.md)** (`.xml`) — Good alternative for
  whole-number or NTSC timelines with linked A/V groups and keyframes.
- **[OpenTimelineIO](otio.md)** (`.otio`) — Clean edit structure, folded
  sequences, constant speed, and markers.
- **[CMX 3600 EDL](edl.md)** (`.edl`) — Single-track cuts, dissolves, and
  markers for traditional conform workflows.
