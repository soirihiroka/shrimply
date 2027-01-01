# VEGAS Pro

Shrimply imports Sony and MAGIX VEGAS Pro projects (`.veg`) alongside their
source media. If you moved the project from Windows, keep the media files in
the same folders relative to the `.veg` file. See
[Timeline Interchange](../interchange.md#media-handling) for media path and
MKV/WebM handling.

## Import

Only the **Supported** and **Approximate** rows below are converted; everything
else is omitted. A project must contain at least one supported file-backed
event to convert.

| VEGAS Pro feature | Status | What you get |
| --- | --- | --- |
| Canvas size and frame rate | Supported | Taken from the VEGAS project settings; event boundaries snap to the project frame grid. |
| Video and audio tracks | Supported | Track order and track mute states are preserved. |
| Overlapping events on one track | Approximate | Placed onto adjacent tracks. |
| File-backed video, audio, and still events | Supported | Cuts, trims, active takes, and event groups come across; grouped surround channels share one audio clip. |
| Playback speed and reversed subclips | Approximate | Converted; verify retimed and reversed subclip boundaries against the original timeline. |
| Event opacity, gain, and edge fades | Approximate | Converted; check levels and fade curves against the original mix. |
| Markers and regions | Approximate | Become timeline comments preserving text and range. |
| Titles, generated media, and nested `.veg` projects | Not imported | Skipped; render them to media files in VEGAS before converting. |
| Pan/crop, track motion, effects, loops, envelopes, and mixer routing | Not imported | Omitted; render effect-heavy events in VEGAS before converting. |

## Export

Shrimply does not export native `.veg` projects. To move a Shrimply timeline
into VEGAS Pro, export [Final Cut Pro 7 XML](premiere.md) (`.xml`) or
[CMX 3600 EDL](edl.md) (`.edl`), or render intermediate media via
[Export](../export.md).
