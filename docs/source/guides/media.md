# Media

## Import media

Move the playhead to the desired start time, then select the destination track.
Click <img class="action-icon" src="../../../assets/icons/plus-symbolic.svg" alt="Add"> **Add** in that track's controls and choose <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/document-open-symbolic.svg" alt="Import"> **Import
Media…** or **Import Captions…**. The file is inserted at the playhead on the
track whose menu you opened. If several tracks of that type are selected, the
file goes on all of them.

Video and audio files can only be imported to video or audio tracks. WebVTT
files can only be imported to caption tracks. MKV and WebM imports ask for
confirmation before losslessly remuxing to MP4 in the source file's directory.
An existing MP4 is never overwritten. The timeline uses the new MP4, and after
a successful import a dialog offers to keep or delete the original. Keeping the
original is the default; cancelling or failing the import never deletes it.

### Supported formats

Shrimply recognizes these source types:

| Type | Formats |
| --- | --- |
| Timeline video containers | MP4 and MOV |
| Video inputs that require remuxing | MKV and WebM. Shrimply copies the compressed streams into an MP4 and inserts that file. Import fails for incompatible codecs, attachments, or supplemental packet data such as VP9 WebM transparency. |
| Video codecs | H.264/AVC, H.265/HEVC, AV1, VP8, VP9, and other codecs supported by the active GPU backend's FFmpeg hardware decoder |
| Images and documents | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, GIF, SVG, and PDF |
| Audio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus, and WAV |
| Captions | WebVTT |
| Layered images | PSD and Krita |
| 3D content | OBJ, GLB, and PLY |
| Application and animation sources | [Blender files](blender.md), [Manim scenes](manim.md), and [Ebi scenes](../ebi/editor-and-presenter.md) |

Project opening additionally accepts native Shrimply projects, Shrimply JSON,
OpenTimelineIO, and [Kdenlive projects](kdenlive-import.md).
Saving an imported OpenTimelineIO or Kdenlive project puts its MKV and WebM
derivatives beside the new project. Clips that share a source share one MP4.
Relink missing MKV or WebM files before importing.

Video playback and decoding require a supported GPU; see [Linux](../linux.md),
[macOS](../macos.md), or [Windows](../windows.md) for system requirements.

## Create media

Move the playhead to an empty point on the destination track and click <img class="action-icon" src="../../../assets/icons/plus-symbolic.svg" alt="Add">
**Add**. The new item starts at the playhead, uses the default visual duration,
and ends early rather than overlapping the next item.
Nothing is created if the playhead is already inside an item on that track.

On a video track, the menu provides:

| Icon | Description |
| --- | --- |
| <img class="action-icon" src="../../../assets/icons/draw-text-symbolic.svg" alt="Text"> | **Text** creates a text layer using the default font. |
| <img class="action-icon" src="../../../assets/icons/shapes-large-symbolic.svg" alt="Shape"> | **Shape** creates a vector shape. Rectangle, ellipse, triangle, star, arrow, diamond, polygon, heart, and cross shapes are available in the inspector. |
| <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/categories/applications-graphics-symbolic.svg" alt="Paint"> | **Paint** creates a layer for drawing strokes directly on the canvas. |
| <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/legacy/preferences-desktop-wallpaper-symbolic.svg" alt="Background"> | **Background** creates a full-canvas background layer. |
| <img class="action-icon" src="../../../assets/icons/3d-object-symbolic.svg" alt="3D Scene"> | **3D Scene** creates a scene that can contain shapes, text, models, lights, and a ground plane. |
| <img class="action-icon" src="../../../assets/icons/video-generation-symbolic.svg" alt="Video Generation"> | **Video Generation** creates an AI video-generation item. This requires the [Shrimply server](../server/index.md). |

On an audio track, the menu provides:

| Icon | Description |
| --- | --- |
| <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/mimetypes/font-x-generic-symbolic.svg" alt="Text to Speech"> | **Text to Speech** creates an item that generates speech from text using the Shrimply server. |
| <img class="action-icon" src="../../../assets/icons/sound-symbolic.svg" alt="Audio Generator"> | **Audio Generator** creates a procedural audio item configured in the inspector. |

## Record content

* On a video track, click <img class="action-icon" src="../../../assets/icons/screencast-recorded-symbolic.svg" alt="Screen recording"> **Screen Recording**, choose a
  screen or application in the system capture dialog, and click the same button
  again to stop. The recording starts at the playhead and stops before the next
  item on the track.
* On an audio track, click <img class="action-icon" src="../../../assets/icons/mic-1-symbolic.svg" alt="Microphone"> **Microphone** to start recording from
  the default microphone. Click the same button again to stop.

The active recording button turns red. Recording advances playback and places
the finished item on that track at the original playhead position. Start from
an empty point so the recording does not overlap an existing item.
