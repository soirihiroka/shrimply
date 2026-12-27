# Kdenlive

Shrimply imports and exports Kdenlive project files (`.kdenlive`, MLT XML).
Import uses original media paths and ignores proxies; export writes a
self-contained `.kdenlive` project referencing your local media files. See
[Timeline Interchange](../interchange.md#media-handling) for media path and
MKV/WebM handling.

Only **Supported** and **Approximate** rows are transferred; everything else is
omitted.

## Project and timeline

| Kdenlive feature | Import | Export | Notes |
| --- | --- | --- | --- |
| Frame rate and canvas size | Supported | Supported | Read from and written to the MLT `<profile>`. |
| Pixel aspect, scan mode, color metadata, profile name, and audio settings | Not imported | Not exported | Shrimply keeps its own defaults on import and writes progressive square-pixel 709 metadata on export. |
| Project name | Approximate | Supported | Import uses the `.kdenlive` filename; export writes the Shrimply project name onto the main sequence tractor. |
| Video and audio track order | Supported | Supported | Black and timeline-preview tracks are ignored on import; export creates a standard `black_track` plus audio and video track tractors. |
| Track enabled state | Supported | Supported | Maps to and from MLT's `hide` attribute (`audio`, `video`, or `both`). |
| Track audio gain | Approximate | Supported | Constant track `volume` / `gain` filters map directly to and from Shrimply audio track gain. |
| Gaps, clip positions, in/out trims, and source durations | Supported | Supported | Positions, `<blank>` gaps, and inclusive MLT `in`/`out` trims follow the project frame rate. |
| Both lanes of one Kdenlive track | Approximate | Not exported | On import, each non-empty lane becomes its own track and lane mixes are dropped. |
| Nested sequences | Approximate | Approximate | Used nested sequences become folded sequences on import and nested `<tractor>` sequences in `main_bin` on export. |
| Mixes, crossfades, wipes, and compositions | Not imported | Not exported | Track-level mixes and compositions are omitted; clip edge fades are supported (see Video/Audio effects below). |
| Timeline guides and clip markers | Approximate | Approximate | Sequence guides and category colors map to and from timeline comments; clip markers attach via `kdenlive:markers`. Point guides use one frame on import. |
| Clip groups, zones, notes, bin folders, thumbnails, and unused bin clips | Not imported | Not exported | Dropped. |

## Media and generators

| Kdenlive source | Import | Export | Notes |
| --- | --- | --- | --- |
| Video and audio files | Supported | Supported | Preserves selected video/audio stream (`vstream`/`astream`) and disabled clip state. |
| JPEG, PNG, WebP, BMP, TIFF, GIF, SVG, and PDF | Supported | Supported | Imported as images (first page for PDF); exported as local `avformat` producers. |
| Krita and PSD layered images | Supported | Supported | Layers are imported with nearest-neighbor scaling. |
| Constant speed, reverse playback, and pitch preservation | Supported | Supported | Transfers via MLT `timewarp` (`warp_speed`, `warp_resource`, `warp_pitch`). Freeze frames export with the MLT `freeze` filter. |
| Variable speed (time remap) | Not imported | Not exported | Speed ramps are omitted; use `.fcpxml` for speed ramps. |
| Source dimensions, stream selection, and media rotation | Supported | Supported | Stream selection transfers in both directions; EXIF/container rotation is read on import. |
| Proxies | Approximate | Not exported | Import always uses the original file path and ignores proxies. |
| Solid color | Supported | Supported | Transfers via MLT `color` producer including alpha. |
| Color bars | Approximate | Approximate | Maps between `frei0r.test_pat_B` and Shrimply's Test Pattern. |
| White noise | Approximate | Approximate | Maps between MLT `noise` and Shrimply's White Noise generator. |
| Counter, including its beep | Approximate | Not exported | Imported as animated text plus one-frame 1 kHz sine clips. |
| Title clips (`kdenlivetitle`) | Not imported | Approximate | Export writes Shrimply text clips as `kdenlivetitle` XML (`QGraphicsTextItem`) with font, size, color, bold/italic, and alignment. |
| Image sequences, slideshows, and missing-media placeholders | Not imported | Not exported | Missing media paths are preserved for relinking on import. |

Color bars, white noise, and counter clips in Kdenlive projects are often
stored in separate `.mlt` files next to the project; those files must be
readable during import.

## Video effects

On import, only enabled effects on a timeline clip are imported (effects on the
bin clip, track, or sequence are skipped).

| Kdenlive effect | Import | Export | Notes |
| --- | --- | --- | --- |
| Transform (`qtblend`) | Approximate | Approximate | Position, scale, rotation, opacity, and keyframes transfer in both directions (including non-uniform scale). Stacked transforms combine on import. |
| Blend modes (`qtblend`) | Supported | Supported | Normal, Add, Multiply, Screen, Overlay, Darken, Lighten, Color Dodge, Color Burn, Hard Light, Soft Light, Difference, and Exclusion map natively. Unrecognized modes become Normal. |
| Crop (`qtcrop`) | Approximate | Approximate | Animated rectangular crop transfers in both directions. Rounded, circular, or colored padding becomes a plain rectangle on import. |
| Gaussian, box, and directional blur | Approximate | Approximate | `avfilter.gblur` preserves RGB/Alpha/RGBA planes and keyframes; `avfilter.dblur` preserves radius and angle; box blur approximates with Gaussian blur on import. |
| Chroma key and luma key | Approximate | Approximate | `chroma` (key color, similarity) and `frei0r.lumakey` (threshold, softness, invert) transfer with keyframes. |
| Lift / gamma / gain and white balance | Supported | Supported | Per-channel RGB `lift_gamma_gain` and `frei0r.colgate` Kelvin temperature map to and from Shrimply Color Grading with keyframes. |
| Saturation, hue shift, brightness, contrast, and `avfilter.eq` | Supported | Supported | Maps to and from Color Correction with keyframes (`avfilter.eq`, `frei0r.hueshift0r`, `brightness`). |
| 3D LUT (`avfilter.lut3d`) | Supported | Supported | Transfers the LUT file path directly. |
| Invert, mirror / flip, pixelate, vignette, sharpen, duotone, posterize, threshold, glow, emboss, edge detection, kaleidoscope, lens distortion, chromatic aberration, glitch, noise / grain, dithering | Approximate | Approximate | Mapped to and from the matching MLT/`frei0r`/`avfilter` effects with animated parameters where supported. |
| Fade from or to black | Supported | Supported | Maps to and from clip intro and outro fades (`fade_from_black`, `fade_to_black`). |
| Selective color correction, radial/zoom blur, drop shadow, and other video effects | Not imported | Not exported | Omitted. |

## Effect masks

| Kdenlive mask | Import | Export | Notes |
| --- | --- | --- | --- |
| Rectangle and ellipse Alpha Shapes (`mask_start-frei0r.alphaspot`) | Approximate | Approximate | Transfers position, size, rotation, feather, invert, and keyframes for all supported raster video modifiers listed above. |
| Other mask shapes, modes, nested groups, or groups with unsupported effects | Not imported | Not exported | Omitted. |

## Audio effects

| Kdenlive audio feature | Import | Export | Notes |
| --- | --- | --- | --- |
| Clip fade in and fade out | Supported | Supported | Maps to and from clip audio fades (`fadein`, `fadeout`). |
| Constant gain and animated volume | Supported | Supported | Maps to and from decibel Gain modifier (`volume`) with keyframes. |
| Track volume / gain | Approximate | Supported | Constant track gain maps to and from track `<filter mlt_service="volume">`. |
| Pan / balance, low-pass / high-pass filter, pitch shift, 3-band EQ, compressor, limiter, noise gate, echo, chorus, tremolo, loudness normalize | Approximate | Approximate | Mapped to and from `panner`, `avfilter.lowpass`, `avfilter.highpass`, `rbpitch`, `ladspa.1197`, `avfilter.acompressor`, `avfilter.alimiter`, `avfilter.agate`, `avfilter.aecho`, `avfilter.chorus`, `avfilter.tremolo`, and `loudness` with keyframes. |
| Reverb, distortion, and every other audio effect | Not imported | Not exported | Omitted. |

## Captions

| Kdenlive caption feature | Import | Export | Notes |
| --- | --- | --- | --- |
| Subtitles on the active sequence (ASS) | Approximate | Not exported | On import, timing, text, line breaks, and hard spaces come across with default bottom-center styling; hidden tracks stay disabled. For export, save standalone ASS captions via [Export](../export.md#captions-and-plain-text). |
| Captions in nested sequences and other subtitle formats | Not imported | Not exported | Omitted. |

## When import stops

Import writes nothing if the project structure is invalid, or if a supported
effect or an attached file it needs is malformed. That includes a broken
project file, a missing frame rate or timeline, bad values in a supported
effect, and an unreadable PDF, layered image, subtitle file, or generator
file.
