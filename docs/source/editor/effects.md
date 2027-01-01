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
[transitions](transitions.md#visual-intros-and-outros). You can add **Gaussian
blur**, **Invert**, and other pixel effects directly to text and shapes. The
source stays editable. Place path effects such as **Shaky Path** before the
first pixel effect. Moving **Transform** before or after a blur changes whether
you scale the clean drawing or the blurred result.

Use **Rasterize** when you want to choose the sampling grid. It also works on
images and video. Set the two **Size** values independently. For example, on
a 1920 × 1080 canvas, a 320 × 270 grid with **Nearest** upsampling gives each
sample a 6 × 4 rectangle. Use **Pixelate** for direct block-size controls.

**Pixel aspect ratio** shows the width of one sample divided by its height
at this point in the stack. Changing it edits the horizontal scale of the
next **Transform**, adding a centered Transform if needed. Editing that scale
or the sample grid updates the ratio. No separate stretch value is saved.
For a sheared, masked, or expression-driven transform, edit the transform
directly.

To reuse an effect, choose **Copy** on its card, then **Paste Modifiers** on
the target clip. **Replace Properties** (<kbd>Ctrl+Shift+V</kbd> / <kbd>⌘⇧V</kbd>)
replaces all properties and modifiers on the target clip.

**Animate an Inochi2D puppet from video**

1. Start a compute server. Face capture uses PyTorch on the selected device
   and prefers a CUDA GPU when available. For a local development
   server, run `make dev-compute-server`. The first setup downloads and verifies
   the weights. The server image includes them for offline use.
2. In the desktop editor, select a video and add **Inochi2D** as its first
   enabled modifier. Choose **Capture server** before selecting a model.
   The default runs on localhost. A remote server receives resized JPEG frames
   of the video, including the background. Only use a server you trust.
3. Choose an `.inp` or `.inx` file under **Model**. The puppet replaces the
   video picture. Disable the modifier to see the original again.

The strongest face in each frame drives matching head, eye, brow and mouth
parameters. Conventional names such as `Head:: Yaw-Pitch`, `Eye:: Left:: Blink`
and `Mouth:: Shape` work automatically. Use **Expression strength** to adjust
the movement and keyframe **Physics** to release or restart secondary motion.

The puppet has its own transform. Position is an offset from the canvas center.
Scaling redraws the mesh at output resolution. Fine detail still depends on
the model's textures.

Preview can show the resting pose or the latest solved frame while capture
and simulation run. The editor caches facial motion locally for reuse across
puppets. Reframing the puppet leaves capture and simulation intact. Export
waits for the requested pose. If the first capture fails, check the server
and model, then disable and enable the modifier to retry.

With the [CLI](cli.md), pass the model when adding the modifier. Replace the
project, clip ID and file path with your own. Remove `--dry-run` to apply it.

```sh
shrimply --project shot.shrimplydb clips add-modifier --item-id "$CLIP_ID" --modifier Inochi2D --index 0 --model /path/to/avatar.inx --dry-run
```

For direct control over individual rig parameters and physics drivers, see
[Inochi2D in Ebi](../ebi/elements/media.md).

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
[imported project](interchange.md) specifies another level. You can reorder, disable,
or delete it like any other modifier.

### Audio ducking

Select an audio clip and choose **Role** in **Playback** (**Output** for
generators and keyboards). Leave narration on **Primary** and set music to
**Background**. When Primary audio is audible, Background audio fades down
by 12 dB. It stays low through short pauses and fades back up during longer
silences. This works across tracks in playback and export and preserves your
Gain settings.

Shrimply initially selects Background for music with artist credits and
either cover art or an album and track number. Recordings, tagged speech,
and files without enough information start as Primary. You can change the
role at any time.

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
| Raster: transform & bounds | Transform, Crop (percentage or pixels), Corner Pin, Texture bounds, Sampling, Lens distortion, Camera shake |
| Raster: color & tone | Color correction, Color grading, Color curves, Color space transform, LUT, Channel mixer, Duotone, Invert, Posterize, Threshold, Dithering |
| Raster: blur, glow & sharpen | Gaussian blur, Directional blur, Radial blur, Zoom blur, Bokeh blur, Tilt-shift, Sharpen, Glow, Vignette |
| Raster: lighting | Lens flare, Anamorphic streaks, Starburst, Halation, Light rays, Light leaks, Light sweep |
| Raster: time & noise reduction | Echo, Time displacement, Video denoise |
| Raster: keying, mattes & cache | Opacity, Chroma key, Luma key, Mask, Segment Anything 2, Transparent Fill, Alpha outline, Drop shadow, Cache |
| Raster: stylize & warp | Kuwahara, Mosaic, Dots, Halftone, CRT, Noise, Chromatic aberration, Edge detection, Emboss, Erode, Fisheye, Twirl, Bulge, Wave, Mirror, Kaleidoscope, Displacement map, Turbulent displacement, Glitch |
| Audio | Cache, Gain, Pan, Pitch, Denoise (RNNoise / DeepFilterNet), 3-band EQ, Filter, Noise gate, Stereo width, Tremolo, Bitcrusher, Chorus, Compressor, Limiter, Reverb, Close up, Phone mic, Echo, Distortion, [Voice Change](integrations/local-ai.md#speech-and-voice) |

For a speed zoom with colored edges, add **Zoom blur** and raise **Color split**.
Move **Center** to the point that should stay sharp. To add reflections from a
light source, position **Lens flare** over it. **Anamorphic streaks** and
**Starburst** pick up bright areas in the clip. Raise **Threshold** to isolate
the brightest highlights.

In **Color curves**, choose a channel and drag the points vertically. RGB and
the individual color channels have five fixed input levels. The three hue
curves have six points around the color wheel. Each channel keeps its changes
when you switch to another. Animate individual points or use **Mix** to fade
the entire correction.

To drive **Displacement map** with another clip, drag **Source** onto that
clip in the timeline. Red controls horizontal displacement and green controls
vertical displacement. Mid-gray and transparent areas leave the image in
place. **Phase** rotates the displacement direction. Clear the source to
return to the procedural map.

Three modifiers use earlier frames from the same clip, including the effects
above them in the stack. At the start of a clip they use only the available
frames.

- **Echo** blends earlier copies of the clip. Set **Frame spacing** for the
  distance between copies and **Decay** for how quickly the trail fades.
- **Time displacement** sweeps through earlier frames across the image.
  **Angle** controls the direction and **Frames** limits the delay.
- **Video denoise** aligns up to four earlier frames and smooths nearby pixels
  within each frame. Lower **Threshold** to preserve more detail. Set
  **Temporal strength** to zero for spatial filtering alone. The desktop
  renderer uses optical flow. The browser searches for motion within one pixel.

Each additional frame needs memory. If a stack exceeds the renderer's budget,
lower **Frames** or **Copies**, or bake the earlier effects with **Cache**.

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
