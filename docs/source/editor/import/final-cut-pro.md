# Final Cut Pro

Open a Final Cut Pro XML export (`.fcpxml`) or bundle (`.fcpxmld`) to convert its first project timeline into a `.shrimp` project. If the file chooser opens `.fcpxmld` as a folder, select `Info.fcpxml` inside it.

In Final Cut Pro, activate the timeline and choose **File → Export XML** (export one project at a time if you need separate Shrimply projects). Keep referenced media available; relative URLs resolve from the XML folder, and offline local files stay linked for relinking. Shrimply prefers original media references and falls back to proxies when needed.

## What transfers

- Project frame size and frame rate, when available.
- Primary storyline, connected clips, secondary storylines, and gaps (starting at zero from the export's timecode origin).
- File-backed video, still images, and audio, including trims, split audio edits, and basic clip volume.
- Compound/synchronized clips and selected multicam angles (flattened to editable clips).
- Basic fit, fill, scale, position, rotation, and opacity on media clips.
- Caption/title text (default styling) and markers (as comments).

Transitions become cuts. Retime curves, audio effects/routing, color corrections, generator effects, Motion templates, and container-level visual adjustments on flattened clips are omitted.
