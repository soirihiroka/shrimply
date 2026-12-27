# OpenTimelineIO

Shrimply imports and exports plain `.otio` timelines (`Timeline.1` /
`Stack.1`). On import, choose the canvas size and frame rate in the import
dialog (match the original sequence settings for the closest timing). See
[Timeline Interchange](../interchange.md#media-handling) for media path and
MKV/WebM handling.

Only **Supported** and **Approximate** rows are transferred; everything else is
omitted.

| OTIO feature | Import | Export | Notes |
| --- | --- | --- | --- |
| Project name | Supported | Supported | Stored as the timeline name (import falls back to the `.otio` filename). |
| Canvas size and frame rate | Not imported | Approximate | Core OTIO does not store canvas size; export writes the project frame rate into `RationalTime.1` values, and import lets you pick canvas size and frame rate. |
| Video and audio tracks | Supported | Supported | Track order, enabled state, and Shrimply track gain metadata transfer in both directions. |
| Clips, disabled clips, and gaps (`Clip.1`, `Clip.2`, `Gap.1`, `Filler.1`) | Supported | Supported | Cuts, trims, disabled state, and gaps transfer cleanly. Import snaps to the output frame grid and skips clips shorter than one frame. |
| Source trims and media timecode | Supported | Supported | Uses `source_range` and `available_range`. |
| Local media (`ExternalReference.1`) | Supported | Supported | Supports absolute paths, relative paths, and `file:` URLs. Offline local files keep their paths for relinking on import. |
| Nested stacks and tracks | Approximate | Approximate | Folded sequences transfer as nested `Stack.1` nodes with trims applied. |
| Transitions (`Transition.1`) | Approximate | Approximate | Dissolves (`SMPTE_Dissolve`), named transitions (`Custom_Transition`), and edge fades transfer between touching clips or clip edges. |
| Constant speed, reverse, and freeze (`LinearTimeWarp.1`, `FreezeFrame.1`) | Approximate | Supported | Constant speed, reverse playback, and freeze frames transfer via standard OTIO time effects. |
| Generators (`GeneratorReference.1`) | Approximate | Approximate | Solid color (`kdenlive:SolidColor`), SMPTE bars (`SMPTEBars`), white noise (`WhiteNoise`), and Shrimply text (`shrimply:Text`) transfer in both directions. |
| Clip and timeline markers (`Marker.2`) | Approximate | Approximate | Clip markers attach to clips; timeline comments transfer as stack-level markers with color names. |
| Shrimply clip metadata | Approximate | Approximate | Static opacity, blend mode, gain, pan, and stream index round-trip via `metadata.shrimply`. |
| Transform, crop, keyframes, visual/audio effects, and captions | Not imported | Not exported | Omitted; use [Final Cut Pro XML](final-cut-pro.md), [Kdenlive](kdenlive.md), or [FCP7 XML](premiere.md) for effects and keyframes. |
| OTIO bundles (`.otioz`, `.otiod`) | Not imported | Not exported | Plain `.otio` files with separate local media only. |
