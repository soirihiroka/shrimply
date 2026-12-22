# Media

## Adding files and supported formats

Drag files onto the [Timeline](timeline.md) or Media Bin, or select a track and
choose **Add → Import Media…** (or **Import Captions…** on a caption track).
Video and audio files go on video or audio tracks; WebVTT files go on caption
tracks.

### Pasting media links

On desktop, paste one YouTube, X (Twitter), or Pixabay link on the timeline.
**Paste Text** inserts the original text at the playhead. **Paste Media**
imports one file at that position and records the public link under **Source URL**
in the Media Bin. Shared projects upload the imported file through normal sync.

- **YouTube and X** use the [yt-dlp executable](https://github.com/yt-dlp/yt-dlp#installation)
  on your PATH. To use a specific installation, enter its absolute path in
  **Settings → Integrations → yt-dlp**. Flatpak uses the host installation.
  Install FFmpeg to merge audio and video. For full YouTube support, install
  [yt-dlp-ejs and a supported runtime](https://github.com/yt-dlp/yt-dlp/wiki/EJS)
  such as Deno or Node.js. Official yt-dlp executables include yt-dlp-ejs.
  Shrimply ignores personal yt-dlp config files and imports a single recorded video.
- **Pixabay** file links download directly. For a page link, choose a download
  in the browser window that opens. Shrimply imports the completed file and
  closes that window. Close it before downloading to cancel. Choose a Chromium-based
  browser under **Settings → Integrations → Browser** if needed.

Shrimply starts the installed yt-dlp on each media paste. If a site changes,
[update yt-dlp](https://github.com/yt-dlp/yt-dlp#update) with the package manager
you used to install it, or run `yt-dlp -U` for an official standalone binary.
You can keep using the same Shrimply version.

### MKV and WebM remuxing

Opening an `.mkv` or `.webm` file prompts before losslessly copying its streams
into a new `.mp4` in the same folder (existing `.mp4` files are never
overwritten). After insertion, a dialog offers to keep or delete the original
file; keeping it is the default, and cancelling or failing never deletes it.
Files with incompatible codecs, attachments, or VP9 alpha packets cannot be
remuxed.

### Supported formats

| Category | Formats |
| --- | --- |
| Timeline video containers | MP4 and MOV |
| Remuxed video inputs | MKV and WebM (copied losslessly into MP4 on import) |
| Video codecs | H.264/AVC, H.265/HEVC, AV1, VP8, VP9, and codecs supported by your GPU backend's FFmpeg hardware decoder |
| Camera RAW (desktop add-on) | RED R3D (`.r3d`) and Blackmagic RAW (`.braw`) via [Nonfree Codecs](integrations/nonfree-codecs.md) |
| Images and documents | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG, and PDF |
| Layered artwork | Photoshop (`.psd`) and Krita (`.kra`, static or animated) |
| Audio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus, and WAV |
| Captions | WebVTT (`.vtt`) |
| 3D content | OBJ, GLB, PLY, and 3D Gaussian Splatting |
| Procedural and external scenes | [Ebi](#ebi-clips) (`.ebi` / `.sanim`), [Blender](integrations/blender.md) (`.blend`), and [Manim](integrations/manim.md) (`.py`) |

To convert projects from other video editors, see [Import](import.md). For
generated speech, video, and audio clips, see [Local AI](integrations/local-ai.md) and [Google AI](integrations/google-ai.md).

## Krita and layered images

PSD and `.kra` clips expose individual layer visibility toggles in the
Inspector. Animated `.kra` files use the frame rate and playback range saved in
Krita, including the last frame:

- Open **Krita → Mode** in the Inspector to switch between **Video** (plays cel
  drawings, opacity keyframes, and animated Free Transform masks) and **Single
  Frame** (freezes the frame and transform mask active when the file was saved,
  keeping clip length and layer toggles).
- Krita audio links are ignored (import soundtrack files onto an audio track
  separately). Warp, cage, liquify, and mesh masks are unsupported.

## Ebi clips

Drag an `.ebi` file onto a video track, or create an embedded script from
**Media Bin → + → New Ebi File** (legacy `.sanim` files also work). Saving the
script, an imported module, or a data file reloads the clip automatically:

- Values declared with [`reflect(...)`](../ebi/variables.md#reflected-inputs)
  appear as Inspector controls in Effect, and `export` / `sig` values connect
  across clips under Signals (or via `shrimply ebi get` and `shrimply ebi set`).
- Switch to **Source** in the Inspector to edit the script (and toggle
  **Preview** to play the isolated scene), or open
  [Scopes](index.md#scopes-and-audio-monitor) to inspect the live Ebi Element
  Tree and pick elements on the canvas.
- Named [`wait_until("cue", at=...)`](../ebi/animation.md#sync-with-narration)
  cues appear along the bottom edge of the clip. Drag a cue marker horizontally
  on the timeline (or edit its timestamp in the Inspector) to retime pauses to
  narration without shifting later cues.

## 3D content

Import `.obj`, `.glb`, `.ply`, or 3D Gaussian Splatting files onto a video
track, or create an empty scene with **Add → Add clip… → 3D Scene**. On `.obj`
scenes, add lights, ground planes, and 3D primitives through
[3D Scene modifiers](effects.md#modifier-catalog). To match the 3D camera to
live footage on another track, see
[3D camera tracking](integrations/local-ai.md#segmentation-tracking-and-ocr).

Select a 3D Scene clip and open **Render Style → Scene Renderer** to choose how
Shrimply draws the scene in preview and export. **Ray tracing** is the default.
It supports all camera types, environment lighting, ground planes, shadows,
reflections, and the PBR, Toon, and Depth shaders.

With a perspective or orthographic camera, choose **Rasterization** for
depth-tested meshes, 3D shapes, and 3D text. This mode uses diffuse lighting,
vertex colors, and base-color textures. For a tracked camera, the projection
must stay perspective throughout the clip. Switch back to **Ray tracing**
to restore the saved ray-tracing settings.

## Captions

Add a caption track and drag in a `.vtt` file (**Add → Import Captions…**),
create cues manually, or transcribe an audio track with
[Local AI speech-to-text](integrations/local-ai.md#speech-and-voice):

- Select a caption clip to edit its text and writing direction (Horizontal,
  Vertical RTL, Vertical LTR, Rotated LTR, Rotated RTL) in **Text**.
- Toggle per-clip Layout and Appearance overrides (font, scale, text/background
  colors, and edge style) in **Effect**.
- Set project-wide caption font size and background in **Settings →
  Appearance**, track language tags in **Track**, and subtitle output options in
  [Export](export.md#captions-and-plain-text).
