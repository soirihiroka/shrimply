# Adobe Premiere Pro

Shrimply imports native Premiere Pro projects (`.prproj`) and legacy Final Cut
Pro 7 XML files (`.xml`, `xmeml` root), and exports FCP7 XML (`.xml`) for
Premiere Pro. In Premiere Pro, choose **File → Export → Final Cut Pro XML** to
export a sequence (see
[Adobe's XML export guide](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html)).
Legacy `xmeml` files from other editors, including DaVinci Resolve, follow the
same rules. See [Timeline Interchange](../interchange.md#media-handling) for
media path and MKV/WebM handling.

## Import

Only the **Supported** and **Approximate** rows below are converted; everything
else is omitted.

| Premiere Pro feature | Status | What you get |
| --- | --- | --- |
| Sequence selection | Approximate | Only the first sequence in the file is imported. Export a single sequence to XML to choose another. |
| Project name, frame rate, and canvas size | Supported | Taken from the sequence. Uses Shrimply's default canvas size if dimensions are absent. |
| Video and audio tracks | Supported | Track order and enabled/muted state are preserved. |
| Exploded stereo tracks (`.xml`) | Supported | Paired stereo channel tracks exported by Premiere are reassembled into a single track. |
| Clips, cuts, gaps, trims, stream index, and clip enablement | Supported | File-backed video, image, and audio clips keep timeline range, source trims, duration, stream index (`.xml`), linked A/V groups (`.xml`), and enabled/muted state. |
| Overlapping clips | Approximate | Moved onto adjacent tracks. |
| Local media paths | Supported | Resolved from the project or XML. Native `.prproj` also falls back to stored relative paths when project and media move together. Offline files keep their paths for relinking. |
| Constant speed, reverse, and freeze | Approximate | Forward speed, reverse playback, and freeze frames are imported in both `.prproj` and `.xml` (`Time Remap`). Variable speed ramps are omitted. |
| Transitions | Approximate | Cut transitions (Cross Fade, Fade Through Color, Wipe, Iris, Clock Wipe, Slide, Push, Zoom, Spin, Flip, audio crossfades) and edge fades are approximated in both `.prproj` and `.xml`. |
| Transform, crop, opacity, and blend modes (`.xml`) | Approximate | Basic Motion (position, scale, rotation, anchor), Crop, Opacity (including keyframes), and `<compositeMode>` blend modes are imported from `.xml`. Omitted in `.prproj`. |
| Audio levels, pan, and common filters (`.xml`) | Approximate | Audio Levels, Audio Pan (including keyframes), and recognized video/audio filters are approximated from `.xml`. Omitted in `.prproj`. |
| Nested sequences, color mattes, bars, and text titles (`.xml`) | Approximate | Nested `<sequence>` items become folded sequences; Color Matte, Bars, and Text generators become backgrounds or editable text clips in `.xml`. Omitted in `.prproj`. |
| Sequence and clip markers (`.xml`) | Approximate | Sequence markers become color-matched comments; clip markers attach to clips in `.xml`. Omitted in `.prproj`. |
| Multicam clips, data tracks, captions, and mixer routing | Not imported | Omitted. |

## Export

Choose **Final Cut Pro 7 XML (`.xml`)** under **Export → File type**. Requires
a whole-number or NTSC frame rate.

| Shrimply feature | Status | What Premiere Pro gets |
| --- | --- | --- |
| Sequence settings, tracks, cuts, trims, and stream index | Supported | Canvas size, rate, video/audio tracks, track and clip enablement, linked A/V groups (`<link>`), and `<sourcetrack>` stream index. |
| Constant speed, reverse, and freeze | Supported | Exported as `Time Remap` (`speed` percentage and `reverse` flag). Variable speed ramps are omitted. |
| Cut transitions and edge fades | Approximate | Cut transitions between touching clips and clip intro/outro fades export as `<transitionitem>` elements. |
| Transform, crop, opacity, and blend modes | Approximate | Basic Motion (scale, rotation, center, anchor point), Crop, and Opacity export with keyframes; blend modes export via `<compositeMode>`. |
| Visual and audio modifiers | Approximate | Recognized video modifiers (blur, sharpen, vignette, invert, glow, chroma/luma key, color correction/grading, LUT, mirror, pixelate, posterize, threshold, emboss, edge detection, lens distortion, film grain, drop shadow) and audio modifiers (low/high-pass filter, pitch, EQ, compressor, limiter, noise gate, echo, chorus, tremolo, reverb, distortion, loudness) export as `<filter>` nodes with keyframed parameters. |
| Audio gain and pan | Approximate | Combined clip and track gain exports as Audio Levels (with keyframes); pan exports as Audio Pan (with keyframes). |
| Generators and text clips | Approximate | Solid Color, Test Pattern, White Noise, and Text clips export as `<generatoritem>` elements. |
| Folded sequences | Approximate | Exported as nested `<sequence>` items inside `<clipitem>`. |
| Timeline comments and clip markers | Approximate | Exported as color-matched sequence and clip `<marker>` elements. |
| Captions and effect masks | Not exported | Omitted; export captions separately via [Export](../export.md#captions-and-plain-text). |
