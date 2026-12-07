# OpenTimelineIO

Open a plain `.otio` timeline in the editor, choose the canvas size and frame
rate, then save the result as a new `.shrimp` project. Choose the settings from
the original sequence for the closest timing. OTIO can record timecode and
media rates, but its core timeline schema has no project canvas or frame rate.

## What comes across

| OTIO feature | Shrimply import |
| --- | --- |
| Video and audio tracks | Track order and enabled state are preserved. |
| Clips and gaps | Both the older `Clip.1` schema and current `Clip.2` schema are supported. Cut positions are rounded to the output frame grid after accumulating source times. A clip that rounds to less than one frame is skipped. A gap at the very end may not extend the Shrimply timeline. |
| Source trims | A clip uses its source range, or the full available media range if the source range is empty. Source timecode is subtracted when the available range sets the media's starting timecode. |
| Nested stacks and tracks | Become editable folded sequences. Track and stack trims are applied. A folded clip plays the media kind of its containing track. |
| Local media | Absolute paths, paths relative to the OTIO file, and `file:` URLs are supported. With multiple media references, the active one is used. Ordinary offline files keep their paths for relinking. |
| Dissolves | Standard SMPTE dissolves become centered crossfades across cuts or fades where a neighboring clip is absent. Asymmetric overlaps are approximated. A dissolve may be shortened to fit the adjacent clips. |
| Constant-speed playback | An enabled, nonzero linear time warp on a file-backed clip changes playback speed while keeping the clip's edit length. |
| Kdenlive solid color | A supported Kdenlive solid-color generator becomes a Shrimply solid background. |

## Import limits

Disabled clips, missing media references and unsupported media types with known
timing leave gaps. The importer reports unsupported transitions and effects.
Freeze frames, speed ramps, markers, custom effects, most generators, image
sequences, remote URLs, and the timeline's starting timecode are omitted. Save
a plain timeline with separate source files if your export tool offers an OTIO
bundle such as `.otioz` or `.otiod`.

See [Import](../import.md#media-handling-on-import) for MKV and WebM handling.
