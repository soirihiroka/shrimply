# Modifiers

Modifiers change how a clip looks or sounds. Select a clip and open **Effect**
in the Inspector to add a modifier and adjust its settings.

## How modifiers combine

Each modifier works on the result of the one above it. To make a background
for a title, use **Color correction** to bring out the warm tones in a sunset,
**Crop** to frame the sun, and **Gaussian blur** to soften the details behind
the text.

![The same sunset at each step, from the raw shot to warmer colors, a square crop, and a soft blur.](../img/editor-modifier-stages.svg)

The available modifiers depend on the clip and the effects already applied.
**Vectorize** turns an image into paths for vector effects and
[transitions](transitions.md#visual-intros-and-outros). **Rasterize** turns
content such as shapes or 3D scenes into pixels for effects like blur.

To reuse an effect, choose **Copy** on its card, then **Paste Modifiers** on
the target clip. **Replace Properties** (<kbd>Ctrl+Shift+V</kbd> / <kbd>⌘⇧V</kbd>)
replaces all properties and modifiers on the target clip.

## Built-in clip cards

Above the modifier stack, visual clips provide fixed cards:

- Playback controls speed (exact fractions; negative values play in reverse),
  frame-rate limiting (Native or a custom rate applied to both visuals and
  keyframes), and repeat mode (Repeat, Ping Pong, Hold, or Empty).
- Stabilization offers L1 and MeshFlow camera stabilization (disabled when an
  alpha-mask video stream is active).
- Compositing controls visibility, upsampling, opacity, blend mode, and a
  card-level alpha mask.
- Transform and Motion blur set position, scale, rotation, anchor, and shutter
  angle, phase, and sample count.

Imported audio clips start with a Gain modifier at 0 dB unless an
[imported project](import.md) specifies another level. You can reorder, disable,
or delete it like any other modifier.

## Render caching

Instead of a separate proxy menu, add a Cache modifier at the point in a visual
or audio stack you want to pre-render:

- On raster visual clips, add Cache, pick an H.265 preset (Compact, Balanced,
  High, or Lossless), and click **Bake** (or **Rebake** after upstream changes).
- On audio clips, add Cache, pick Opus (Compact, Balanced, High) or FLAC
  Lossless, and click **Bake** / **Rebake**.

## Three ways to mask

| Approach | How to set it up | Typical use |
| --- | --- | --- |
| Card-header mask | Click the Mask icon in the header of Compositing (on raster output) or any raster modifier card other than Cache. | Restrict opacity or a single effect (such as blur or color grading) to a Rectangle, Ellipse, or Polygon drawn on the canvas with feather, roundness, and invert controls. |
| Clip-to-clip Mask modifier | Add the raster Mask modifier, then drag its **Source** button from the Inspector onto another visual clip on the timeline. | Use animated text, shapes, video, or an Ebi scene on another track as a live alpha or luma matte. |
| Segment Anything 2 | Add Segment Anything 2 (or Transparent Fill), place foreground/background points or a box on the preview canvas, and click **Analyze**. | Track and isolate moving subjects across video frames through an [Inference Server](../servers/compute-server.md). |

## Modifier catalog

| Stage or track | Modifiers |
| --- | --- |
| 3D Scene (`.obj`) | Ground, Point Light, Sun, 3D Object, 3D Shape, 3D Text |
| Vector | Transform, Opacity, Repeat, Shaky path, Path offset (Paint only), HSV, Text mask (Text only) |
| Raster: transform & bounds | Transform, Crop (percentage or pixels), Corner Pin, Texture bounds, Sampling, Lens distortion |
| Raster: color & tone | Color correction, Color grading, Channel mixer, Duotone, Invert, Posterize, Threshold, Dithering |
| Raster: blur, glow & sharpen | Gaussian blur, Directional blur, Radial blur, Zoom blur, Sharpen, Glow, Vignette |
| Raster: keying, mattes & cache | Opacity, Chroma key, Luma key, Mask, Segment Anything 2, Transparent Fill, Alpha outline, Drop shadow, Cache |
| Raster: stylize & warp | Kuwahara, Mosaic, Halftone, CRT, Noise, Chromatic aberration, Edge detection, Emboss, Erode, Fisheye, Twirl, Bulge, Wave, Mirror, Kaleidoscope, Displacement map |
| Audio | Cache, Gain, Pan, Pitch, Denoise (RNNoise / DeepFilterNet), 3-band EQ, Filter, Noise gate, Stereo width, Tremolo, Bitcrusher, Chorus, Compressor, Limiter, Reverb, Close up, Phone mic, Echo, Distortion, [Voice Change](integrations/local-ai.md#speech-and-voice) |

## Keyframes, curves, and expressions

Animatable properties in the Inspector have Keyframes and Expression toggles:

- The keyframe graph edits scalar values in RawValue mode, spatial or color
  velocity in Speed mode, and discrete choices in Step mode, with 73 easing
  presets (Manim Smooth by default) and <kbd>Ctrl+C</kbd> / <kbd>Ctrl+V</kbd>
  (<kbd>⌘C</kbd> / <kbd>⌘V</kbd>) keyframe copy and paste.
- The code toggle next to a property evaluates an [Ebi expression](../ebi/expressions.md)
  from the property's current `value` (such as `value + sin(t * 4) * 20`) and
  can route signals between clips under Signals.

## Paint clips and tools

Selecting a Paint clip (created from **Add → Add clip… → Paint**) adds vector
drawing tools to the left rail of the Preview pane:

| Tool | Shortcut | Action |
| --- | --- | --- |
| Pen | <kbd>B</kbd> | Draw vector strokes (<kbd>[</kbd> / <kbd>]</kbd> resizes the brush; swatches pick a brush texture). |
| Fill | <kbd>F</kbd> | Fill enclosed areas. |
| Eraser | <kbd>E</kbd> | Erase stroke segments. |
| Adjust points | Hold <kbd>Ctrl</kbd> | Reshape control points on existing strokes. |
| Stroke Transform | <kbd>T</kbd> | Move, scale, or rotate selected strokes. |
| Onion skin | −1 / +1 | Overlay adjacent Paint frames for frame-by-frame animation. |
