# Final Cut Pro

Shrimply imports and exports Final Cut Pro XML (`.fcpxml`), and also opens
`.fcpxmld` bundles (select `Info.fcpxml` inside the bundle if your file picker
opens it as a folder). In Final Cut Pro, activate the timeline and choose
**File → Export XML**. For legacy Final Cut Pro 7 XML (`.xml`, `xmeml` root),
see [Adobe Premiere Pro](premiere.md). See
[Timeline Interchange](../interchange.md#media-handling) for media path and
MKV/WebM handling.

Only **Supported** and **Approximate** rows are transferred; everything else is
omitted.

| Final Cut Pro feature | Import | Export | Notes |
| --- | --- | --- | --- |
| Project selection | Approximate | Supported | Import reads the first project timeline; export writes the active Shrimply timeline. |
| Project name, canvas size, and frame rate | Supported | Supported | Any rational frame rate is supported in both directions. |
| Storylines, connected clips, lanes, and gaps | Supported | Supported | Primary/secondary storylines, connected lanes, and gaps align to the frame grid. |
| Video, still image, and audio clips | Supported | Supported | File-backed clips preserve trims, split edits, stream selection (`srcID`), enabled state, and local media paths. On import, proxies are used as a fallback if original media is absent. |
| Compound, synchronized, multicam, and audition clips | Approximate | Approximate | On import, compound/synchronized clips flatten, multicam clips use the selected angle, and auditions use the active clip. On export, folded sequences become `<media>` compound `<ref-clip>` items. |
| Spatial conform, transform, and crop | Approximate | Approximate | Scale, position, anchor, rotation, and trim/crop (`adjust-crop`) transfer with `<keyframeAnimation>` curves in both directions. |
| Opacity and blend modes | Supported | Supported | Static and keyframed opacity (`adjust-blend`) plus all standard blend modes transfer in both directions. |
| Retiming (`timeMap`, `conform-rate`) | Approximate | Approximate | Constant speed, reverse, and freeze transfer natively; variable speed ramps convert to stepped speed keyframes on import and sampled `<timeMap>` points on export. |
| Transitions (`<transition>`) | Approximate | Approximate | Cut transitions and video edge fades transfer on storylines (`<spine>`); recognized transition kinds map by name. |
| Audio volume, fades, and pan | Approximate | Approximate | Static and keyframed dB volume (`adjust-volume`), `fadeIn`/`fadeOut`, and static/keyframed `adjust-panner` transfer in both directions. |
| Common video and audio filters | Approximate | Approximate | Recognized modifiers (blur, sharpen, vignette, invert, glow, chroma/luma key, color adjustments/grading, LUT, mirror, pixelate, posterize, threshold, emboss, edge detection, lens distortion, film grain, drop shadow, EQ, low/high-pass filter, pitch, compressor, limiter, noise gate, echo, chorus, tremolo, reverb, distortion, loudness) transfer as `<filter-video>` / `<filter-audio>` effects with keyframed parameters. Unrecognized effects and Motion templates are omitted. |
| Solid color, bars, and noise generators | Approximate | Approximate | Solid Color, SMPTE Color Bars / Test Pattern, and White Noise transfer as `<video>` generator clips. |
| Titles | Approximate | Approximate | Editable text, font family, size, color, bold/italic, alignment, and visual adjustments transfer via `<title>`. |
| Captions | Approximate | Approximate | Caption tracks transfer as `<caption>` elements with timing, text, and language role. |
| Markers and chapter markers | Approximate | Approximate | Clip markers attach to clips; timeline comments transfer as spine `<marker>` elements. |
