# Final Cut Pro

Open a Final Cut Pro XML export (`.fcpxml`) or bundle (`.fcpxmld`). If the file
picker opens `.fcpxmld` as a folder, select `Info.fcpxml` inside it. In Final
Cut Pro, activate the timeline and choose **File → Export XML**. For legacy
Final Cut Pro 7 XML (`.xml`, `xmeml` root), see
[Adobe Premiere Pro](premiere.md). See
[Import](../import.md#media-handling-on-import) for MKV and WebM handling.

Only the **Supported** and **Approximate** rows below are converted; everything
else is omitted.

| Final Cut Pro feature | Status | What you get |
| --- | --- | --- |
| Project selection | Approximate | Only the first project timeline in the export is imported. Export one project at a time for separate Shrimply projects. |
| Project name, canvas size, and frame rate | Supported | Project name comes from the project element (falling back to the filename); canvas size and frame rate come from the sequence format (or predefined format name), falling back to Shrimply defaults when absent. |
| Storylines, connected clips, and gaps | Supported | Primary storyline, secondary storylines, connected lanes, and gaps starting at zero from `tcStart`. Sub-frame edits snap to the frame grid; edits shorter than one frame are skipped. |
| Video, still image, and audio clips | Supported | File-backed clips keep trims, split audio edits, stream selection, enabled state, and video/audio grouping. Audio tracks separate by lane and role. |
| Media references and proxies | Supported | Resolves `file:` URLs and paths relative to the XML folder. Prefers original media and falls back to proxies when no original path is present. Offline local files keep their paths for relinking. |
| Compound and synchronized clips | Approximate | Flattened to editable clips on the timeline. Container-level visual adjustments are omitted. |
| Multicam clips | Approximate | Flattened to explicitly selected angles. Clips without an explicit angle selection are skipped. |
| Auditions | Approximate | Only the active clip is imported. |
| Spatial conform and transform | Approximate | Static fit, fill, none, scale, position, anchor, and rotation on media clips. Keyframed animation is reduced to static values; adjustments on containers or titles are omitted. |
| Opacity and blend modes | Approximate | Static opacity on media clips is kept; all blend modes become Normal. |
| Clip volume and audio channels | Approximate | Static dB volume (including container gain) comes across; audio is muted when all channels or roles are disabled. Animated volume is reduced to static values. |
| Captions and titles | Approximate | Timing and editable text come across using Shrimply's default styling (captions grouped by role; titles as text clips). Titles without text are skipped. |
| Markers and chapter markers | Approximate | Become comments with their text and duration (at least one frame). |
| Transitions | Not imported | Become straight cuts. |
| Retiming (`timeMap`, `conform-rate`) | Not imported | Omitted. |
| Effects, masks, color corrections, generators, and Motion templates | Not imported | Omitted. |
