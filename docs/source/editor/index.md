# Editing

Create a project, set its canvas size and frame rate, then add media onto the
timeline.

## Workspace

The **preview** shows the edit. The **timeline** arranges clips. Select a clip
to change its settings in the **inspector**.

Use **Effect** to adjust an audio or video clip. Open **Source** to play the full
media without the clip’s trims, speed changes, or effects. Scrubbing there leaves
the timeline playhead in place. **Info** (ⓘ) shows the selected clip’s details.

## Tracks

| Track | Holds |
| --- | --- |
| Video | Footage, images, text, and generated visuals. Upper tracks draw over lower ones. |
| Audio | Sound, recordings, and generated speech. |
| Captions | Timed subtitles you can render or [export separately](#captions-and-plain-text). |
| Comments | Timeline notes excluded from preview and export. |

## Timeline editing

- Drag a clip to move it. Drag an edge to trim it.
- Press <kbd>S</kbd> to split at the playhead or <kbd>Q</kbd> to ripple-trim.
- Use **Group** to move related clips together or **Fold Sequence** to nest
  them on the timeline.

## Media and supported formats

Move the playhead to the desired start time, select the destination track, and
click <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="Add"> **Add**
in that track's controls to choose
<img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/document-open-symbolic.svg" alt="Import"> **Import Media…**
or **Import Captions…**, or drag files directly onto the timeline. If several
tracks of that type are selected, the file goes on all of them.

Video and audio files can only be imported to video or audio tracks. WebVTT
files can only be imported to caption tracks. MKV and WebM imports ask for
confirmation before losslessly remuxing to MP4 in the source file's directory.
An existing MP4 is never overwritten. The timeline uses the new MP4, and after
a successful import a dialog offers to keep or delete the original (keeping is
the default; cancelling or failing never deletes it).

### Supported formats

| Type | Formats |
| --- | --- |
| Timeline video containers | MP4 and MOV |
| Video inputs that require remuxing | MKV and WebM. Shrimply copies compressed streams into an MP4 and inserts that file. Import fails for incompatible codecs, attachments, or supplemental packet data such as VP9 WebM transparency. |
| Video codecs | H.264/AVC, H.265/HEVC, AV1, VP8, VP9, and other codecs supported by the active GPU backend's FFmpeg hardware decoder |
| Camera RAW (optional add-on) | Blackmagic RAW (`.braw`) and RED (`.r3d`) via [Nonfree Codecs](integrations/nonfree-codecs.md) |
| Images and documents | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG, and PDF |
| Audio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus, and WAV |
| Captions | WebVTT |
| Layered images | PSD and Krita |
| 3D content | OBJ, GLB, and PLY |
| External and procedural scenes | [Blender](integrations/blender.md), [Manim](integrations/manim.md), and [Ebi](#ebi-clips) |

Video playback and decoding require a supported GPU. See the
[platform requirements](install.md). To convert existing timelines from other
editors, see [Import](import.md).

**Krita animation.** Drag an animated `.kra` file onto a video track. Shrimply
uses the frame rate and playback range saved in Krita, including the last
frame. Select the clip and open **Krita → Mode** in the inspector to switch
between **Video** and **Single Frame**. Single Frame shows the frame displayed
when you saved the file in Krita. Switching modes keeps the clip length and
layer visibility edits.

Shrimply reads held and cloned drawings, opacity keyframes, and animated
Free Transform masks on layers and groups. A transform mask can pan, scale,
rotate, or shear a drawing without changing its pixels. Single Frame applies
the mask at the saved frame. Video follows the keyframes over time.

Krita audio links are ignored. To include a soundtrack, import the audio
file separately. Warp, cage, liquify, and mesh masks are unsupported.

### Ebi clips

Drag a `.ebi` file onto a video track (the older `.sanim` extension is also
accepted). Saving the script, an imported module, or a data file refreshes the
clip. Extend the clip if the animation gets longer. Values exposed with
[`reflect(...)`](../ebi/variables.md#reflected-inputs) appear in the inspector.

Open **Source** to edit the script. Switch to **Preview** to play the animation
and explore its elements, then select **Source** to return to the script.

In the CLI, use `shrimply ebi get --help` and
`shrimply ebi set --help` to inspect or change reflected parameters.

### Create and record media

- **Create media:** Use **Add** at an empty point on a track. New items stop
  before the next clip. Speech synthesis and video generation require a
  [compute server](../compute-server/install.md).
- **Screen Recording:** On a video track, opens the system capture picker and
  stops before the next clip on that track.
- **Microphone:** On an audio track, records from the default input.

Playback advances while recording, and the recorded clip starts at the original
playhead position.

## Modifiers, keyframes, and transitions

Modifiers run from top to bottom. Select a clip to see its available modifiers
in the inspector. Use **Paste Modifiers** to reuse a copied stack on another
clip.

- **Keyframes and animation:** Add a keyframe at the playhead, then use the
  keyframe graph to adjust timing and easing. Use
  [property expressions](../ebi/expressions.md) for procedural animation.
- **Playback:** Use **Options → Playback → Frame rate** to limit how often a
  visual clip and its keyframed properties update. Choose **Native** for the
  source's usual cadence. The limit applies in preview and export, and the
  keyframe graph keeps its timeline timing. The Playback panel also offers
  speed and repeat where supported.
- Imported audio starts with a **Gain** modifier at 0 dB unless the import
  specifies another level. You can move, disable, or remove it like any other
  modifier.
- **Video modifiers:** Vector modifiers work on paths and raster modifiers work
  on pixels. A modifier that converts between the two changes which modifiers
  can follow it.
- **Transitions:** Drag inward from the **top-left** or **top-right** corner of
  a video or audio clip to add an intro or outro fade, and drag the inner
  handle to resize it. Select the fade on a visual clip and change **Kind**
  in the inspector. Try **Pop** for a springy logo, **Drop** for a bounce,
  or **Rise** for a short slide with a fade. **Whip** adds directional blur
  and **Zoom + Blur** lets you choose the focus point. **TV On** opens a
  thin line into the full picture and **TV Off** reverses it. **Grid** reveals
  or hides the clip with circles, squares, diamonds, or hexagons. **Cell size**
  sets the spacing between centers. **Midpoint radius** sets how large each
  shape is halfway through its growth, as a percentage of the radius needed
  to fill the grid. Set **Direction strength** to 0% to animate all cells
  together. Each end has its own settings.
- **Transitions between clips:** Clear separate edge fades, then click the
  **top of the cut** where two clips touch on the same track. Drag either
  outside handle to resize the transition. Click it to choose **Whip Pan**,
  **Crash Zoom**, **Spin**, **Bounce Push**, **Flip**, or **Glitch** in the
  inspector. Turn off **Linked** to give each clip its own motion and curve.
  For example, spin the outgoing clip away and bring the incoming clip in
  with a bounce. Turning **Linked** back on applies the outgoing settings to
  both clips. **Flip** and **Glitch** also work as intros and outros.

Select an intro, outro, or transition and open **Source** to play or scrub a
demonstration with static A and B samples. Audio transitions show the levels
of A and B. Below the preview you can see the duration, frame count, and
timeline start and end.

## Export

<span id="export-types"></span>

### Video and animation

| Video codec | File types | Hardware encoders | Transparency |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux and Windows), VA-API (AMD and Intel on Linux), VideoToolbox (macOS), MediaCodec (Android) | No |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux and Windows) | No |
| VP8 | MKV, WebM, AVI | CPU only | MKV and WebM |
| VP9 | MP4, MKV, WebM, AVI | CPU only | MKV and WebM |
| ProRes | MOV, MKV, AVI | CPU only | 4444 and 4444 XQ profiles |
| PNG | MOV, MKV, AVI | CPU only | Yes |
| QuickTime Animation | MOV | CPU only | Yes |
| FFV1 | MP4, MOV, MKV, AVI | CPU only | Yes |
| Animated PNG | APNG | CPU only | Yes |
| GIF | GIF | CPU only | Background Alpha below 128 |

Encoder availability depends on your build and device. H.264, H.265, and AV1
also have software encoders. Android can use software MediaCodec encoders for
H.264 and H.265 when the device provides them.

### Audio

| Audio codec | Standalone audio files | Video containers |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | None | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | None | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16-bit) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

### Captions and plain text

| Format or option | Output |
| --- | --- |
| **YTT** | YouTube styling, placement, ruby, and timed spans. |
| **ASS** | Styling, placement, rotation, and timed reveals. Vertical text becomes horizontal. |
| **WebVTT** | Emphasis, ruby, in-cue timing, supported CSS, and placement. Rotated text becomes horizontal. |
| **SRT** | Text and emphasis. Ruby becomes `base (annotation)`. |
| **TXT** | Caption text with line breaks and blank lines between captions. |
| **Tracks** | Merge enabled tracks or export one file per track as `name-track-N.extension`. Blank captions are skipped. |

<span id="command-line-rendering"></span>
For headless terminal rendering, see [CLI](cli.md#render-a-project).
