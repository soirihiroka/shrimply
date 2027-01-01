# CMX 3600 EDL

Shrimply exports CMX 3600 Edit Decision Lists (`.edl`) for traditional conform
and color workflows. Shrimply does not import `.edl` files. See
[Timeline Interchange](../interchange.md#media-handling) for local media path
requirements.

## Export

Choose **CMX 3600 EDL (`.edl`)** under **Export → File type**. Requires a
single enabled video track with local media, up to 999 events, and a frame rate
of 23.976, 24, 25, 29.97, or 30 fps (non-drop timecode under 24 hours).

| Shrimply feature | Status | What the EDL contains |
| --- | --- | --- |
| Single enabled video track | Supported | One video track (`V`) with sequential event numbers (`001`–`999`). Multiple tracks or audio tracks are rejected—use `.xml`, `.fcpxml`, `.kdenlive`, or `.otio` instead. |
| Cuts, gaps, and source trims | Supported | Source in/out and record in/out timecodes plus `* FROM CLIP NAME:` and `* FROM CLIP:` file URL comments. |
| Cut dissolves | Approximate | Transitions between touching clips export as dissolve (`D`) edit codes with frame duration. |
| Constant forward speed | Approximate | Non-1× constant forward speeds export as `M2` motion memory entries. Reverse, freeze, and variable speed ramps are rejected. |
| Timeline comments and clip markers | Approximate | Exported as `* LOC:` comments with timecode, color name, and text. |
| Disabled tracks or clips | Not exported | Skipped. |
| Audio tracks, alternate streams, transforms, opacity, effects, generators, titles, captions, and folded sequences | Not exported | Omitted (or rejected for alternate streams); use `.fcpxml`, `.xml`, `.kdenlive`, or `.otio` for richer timelines. |
