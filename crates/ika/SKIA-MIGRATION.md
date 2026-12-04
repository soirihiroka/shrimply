# Replacing Skia in Shrimply

Shrimply can remove the native Skia dependency. Ika can draw its 2D surfaces
and basic raster 3D through wgpu. Removing Skia also requires replacements for
CPU work such as text shaping, image decoding, SVG import, and color conversion.
Those operations can use Rust libraries and feed their results to Ika.

## Inventory

The baseline at commit 65339009 has 40 crate manifests that declare
`skia-safe`, including target-specific and optional declarations. Another 15
crate manifests mention a Skia-backed crate or feature. The root manifest is
additional. The following list covers direct users and the consumers that keep
Skia types in otherwise independent interfaces. Package names describe the UI
or rendering role. The migration still includes Skia-backed implementations.

| Use | Current code | Replacement and parity needed |
| --- | --- | --- |
| Widgets and editor chrome | `components-nori`, custom controls in GTK, Qt, AppKit and Android, `code-editor-ffi`, inspector and component demos | Nori owns controls and emits Ika shapes. Port the native painters by surface. Preserve pointer capture, scrolling, focus, keyboard input, IME, platform accessibility, theme colors and scale. Native shell controls can remain toolkit widgets. |
| Timeline, framegraph and keyframes | `timeline-nori`, `framegraph-nori`, both keyframe graph crates, native timeline hosts | Share Nori buttons and scrollbars. Port the retained drawing for clips, ruler, waveforms, scrubbing, markers, and curves. Verify the existing input, overscroll, large-project culling, and resize behavior. |
| Preview tools and overlays | `preview-provider-nori`, `preview-interaction-nori`, `paint-edit-nori`, GTK and Qt preview, Android and AppKit hosts | Replace `PreviewCanvas` and direct Skia canvas access with Ika commands. Check captions, guides, transforms, hit testing, onion skinning, fullscreen, and control overlays. |
| Presentation and GPU interop | `surface-gl`, `surface-metal`, `render-vulkan`, `render-metal`, preview compositor and CUDA runtime | Use native handles or host-owned textures with wgpu. Specify ownership, queue synchronization, image layout, DPI, resize, and recovery per platform. The existing Vulkan Manim external-image path is a starting point for zero-copy handoff. GTK GL hosting, Qt, AppKit and Android still need separate verification. |
| Project visuals and compositing | `drawing`, `paint-render`, `visual-core`, `visual-cuda`, `visual-modifiers`, project evaluation and preview/export callers | Port paths, strokes, antialiasing, clips, filters, masks, layer operations and SkSL blends to Ika. Verify blend color space, alpha conventions, animated and wide-gamut output, and preview/export parity. Saved projects use the default recorded drawing path. Their retired strategy key is ignored on load. |
| Text and font services | Font manager and paragraph layout in `components-nori`, document text and captions, font picker, code editor | `ika-fonts` owns shared font descriptors, registration, shaping and outlines. Ika loading cards and Ebi use its Parley/HarfRust and Skrifa path. Verify wrapping, ellipsis, fallback, script shaping, glyph metrics, text selection and emoji coverage before removing Skia text elsewhere. |
| Media and import | `drawing::media`, raster and animated formats, KRA SVG layers, media import, 3D environments | Keep the existing Rust codecs, add a renderer-neutral pixel and metadata representation, and replace remaining Skia decoding and ICC conversion. Check orientation, animation disposal/timing, embedded profiles, legacy PNG gamma, HDR and bit depth. Use the existing SVG parser as a starting point for SVG assets and KRA layers. Ebi’s SVG subset still needs gradient, mask, filter and image parity checks. |
| Capture, export and recording | `editing-runtime`, preview backends, modifier cache, `export-core`, `export-cuda`, `video-recording` | Ika encodes straight-alpha PNGs for frame previews and cached frames. The Metal capture paths read completed RGBA buffers directly. Port recording, watermarks and export surfaces while preserving frame format, color, timing and hardware encoder handoff. |
| Loading visuals and icons | Manim and Blender loading cards, native font-grid spinner, GTK, Qt, AppKit and Android icon adapters | Ika draws loading cards through WebGPU and supplies spinner geometry. Its catalog exposes Adwaita symbolic and full-color SVGs, fixed-size PNGs and Shrimply assets. Ika can recolor the catalog as SVG while preserving transparency, and can prepare tinted WebGPU draws for supported vector paths. Native hosts can render the source artwork with masks, filters or embedded images. |
| Saved data and packaging | Panko’s optional Skia color/geometry conversions, CI, Android build flags, Makefile, Nix and Skia cache packaging | Keep saved-project compatibility through renderer removal. Remove feature flags, Skia-specific assets and prebuilt-cache jobs when every supported application graph is clear. |

Ebi already avoids native Skia. Its SVG and math typesetting paths use
`tiny-skia-path` through `usvg` for path data and stroke geometry. That Rust
crate is independent of `skia-safe` and `skia-bindings`. Keep it in scope if the
requirement extends to package names containing `skia`.

## Code boundaries

- Panko owns shared color and vector types, geometry, numeric interpolation,
  easing curves, transforms, plot statistics and media math. Ebi keeps rational
  color channels and the serialized color format using Panko’s shared color
  storage. The Ebi plot renderer and native frame graph share Panko’s tick-step
  calculation and Ika’s axis and grid geometry.
- `ika-layout` measures and places retained trees, computes unrounded flow and
  scrolling, and caches reflow plans. Ebi maps authored values to Ika
  constraints and supplies media and text measurements.
- `ika-animation` owns periodic clocks, time windows, eased track progress,
  and recursive sequence and parallel scheduling. Ebi describes animation
  nodes and applies the samples to its typed values.
- `ika-2d` supplies paths, tessellation, rounded rectangles and loading circles.
- `ika-icons` owns the native Adwaita and project icon catalog.
- `ika-wgpu` owns scene passes, texture compute and upload, clip and layer
  composition, raster projection, depth, lighting, transparency, and aligned
  RGBA readback. Ebi passes its existing retained commands by reference and
  keeps source evaluation and picking. Shrimply uses the same renderer when it
  renders Ebi clips. The native Manim renderer shares Ika’s readback for
  validation and retains its compiled Manim pipeline.
- Two-dimensional surface shaders use the same bounds, clipping, and draw
  order as ordinary paths. Glass samples the pixels already drawn in its
  compositing layer. Ripples and other surface shaders can draw inline. Ebi’s
  `Material.shader(shader=...)` uses the existing GPU function compiler to
  emit a fragment function directly.
- `ika-image` encodes shared PNG output. Application data, FFmpeg, GPU
  interop, and widget hosting live at the integration boundary.

Nori is now used by the timeline track buttons and horizontal and vertical
scrollbars. The same widgets back the font picker and shared graph scrollbars.
Ebi renders its scene scrollbars through Ika and uses Nori’s geometry in its
browser source editor. The native timeline still paints Nori shapes through
its existing Skia surface. The browser source editor still uses its existing
DOM controls.

## Remaining migration

1. Port one GTK timeline surface end to end. Use Ika commands for Nori controls
   and timeline content, and verify scroll, drag, keyboard, HiDPI, and resize.
   Carry the same Rust widgets to Qt, AppKit and Android through their hosts.
2. Port the text rasterization, media preparation, and the smallest preview
   overlay next. Replace Skia canvas APIs at the preview-provider boundary
   before porting the rest of the timeline and inspector drawing.
3. Port Shrimply’s generated visuals, masks, filters, compositing and export
   paths. Exercise cached, live, CUDA-backed, and external-texture cases
   before removing existing CPU/GPU paths.
4. Keep Ika’s 3D scope to rasterized meshes, simple lighting, depth, and
   transparency. Shrimply’s existing ray-traced and splat modes need their
   own pipelines and can hand color textures to Ika for composition.
5. Remove `skia-safe` and `skia-bindings` only after all supported editor,
   export, and packaging configurations build without them. Inspect the
   resolved dependency graphs on Linux, Windows, macOS and Android and
   compare representative preview and export frames.

Use these searches from the repository root to refresh the file inventory.

```sh
git grep -il 'skia-safe' -- 'crates/**/Cargo.toml'
git grep -ilE 'skia|ganesh' -- '*.rs' ':!external' ':!vendor'
git grep -inEi 'skia|ganesh' -- Makefile .github packaging pkgs android
```
