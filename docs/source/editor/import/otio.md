# OpenTimelineIO

Open a plain `.otio` timeline (`Timeline.1` / `Stack.1`) and choose the canvas
size and frame rate in the import dialog. Match the original sequence settings
for the closest timing. See [Import](../import.md#media-handling-on-import) for
MKV and WebM handling.

Only the **Supported** and **Approximate** rows below are converted; everything
else is omitted.

| OTIO feature | Status | What you get |
| --- | --- | --- |
| Project name | Supported | Taken from the timeline name, falling back to the `.otio` filename. |
| Canvas size and frame rate | Not imported | Chosen in the import dialog (the core OTIO schema does not store them). |
| Video and audio tracks | Supported | Track order and enabled state are preserved. Unsupported track kinds are skipped. |
| Clips and gaps (`Clip.1`, `Clip.2`, `Gap.1`, `Filler.1`) | Supported | Cut positions accumulate source times and round to the output frame grid. Clips shorter than one frame are skipped; a trailing gap may not extend the timeline. |
| Source trims and media timecode | Supported | Uses `source_range`, or `available_range` if omitted, subtracting `available_range` start timecode. |
| Local media (`ExternalReference.1`) | Supported | Supports absolute paths, paths relative to the `.otio` file, and `file:` URLs. Uses the active media reference when multiple exist. Offline local files keep their paths for relinking. |
| Nested stacks and tracks | Approximate | Become editable folded sequences with trims applied. Plays only the media kind matching the parent track. |
| SMPTE dissolves (`Transition.1`) | Approximate | Become centered crossfades between touching clips, or intro/outro fades at clip edges. Asymmetric offsets are approximated and durations may be clamped to adjacent clips. |
| Constant-speed playback (`LinearTimeWarp.1`) | Approximate | Enabled nonzero linear time warps on file-backed clips change playback speed while keeping edit length. If multiple exist on one clip, only the last applies. |
| Kdenlive solid color (`GeneratorReference.1`) | Supported | `kdenlive:SolidColor` on a video track becomes a Shrimply solid background. |
| Disabled clips | Not imported | Preserved as gaps. |
| Missing media, remote URLs, image sequences, and other generators | Not imported | Preserved as gaps. |
| Freeze frames (zero speed), speed ramps, and other effects | Not imported | Omitted. |
| Non-dissolve transitions | Not imported | Become straight cuts. |
| Markers and timeline starting timecode | Not imported | Omitted. |
| OTIO bundles (`.otioz`, `.otiod`) | Not imported | Not accepted; export a plain `.otio` timeline with separate media files. |
