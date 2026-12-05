# Media

## Import media

Linux, macOS, and Windows builds can open local `.braw` and `.r3d` clips with the optional codec worker and the matching vendor adapter. CPU frames travel through shared memory. On Linux, RED footage can stay on the GPU when the CUDA adapter is installed and the renderer uses a compatible NVIDIA device. [Codec worker setup](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec)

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

| Type | Formats |
| --- | --- |
| Timeline video containers | MP4 and MOV |
| Video inputs that require remuxing | MKV and WebM. Shrimply copies the compressed streams into an MP4 and inserts that file. Import fails for incompatible codecs, attachments, or supplemental packet data such as VP9 WebM transparency. |
| Video codecs | H.264/AVC, H.265/HEVC, AV1, VP8, VP9, and other codecs supported by the active GPU backend's FFmpeg hardware decoder |
| Images and documents | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG, and PDF |
| Audio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus, and WAV |
| Captions | WebVTT |
| Layered images | PSD and Krita |
| 3D content | OBJ, GLB, and PLY |
| Application and animation sources | [Blender files](blender.md), [Manim scenes](manim.md), and [Ebi scenes](#ebi-clips) |

The editor opens `.shrimp` projects and imports OpenTimelineIO and
[Kdenlive projects](kdenlive-import.md).
Saving an imported OpenTimelineIO or Kdenlive project puts its MKV and WebM
derivatives beside the new project. Clips that share a source share one MP4.
Relink missing MKV or WebM files before importing.

Video playback and decoding require a supported GPU. See the
[platform requirements](install.md).

## Ebi clips

Drag a `.ebi` file onto a video track. Shrimply also accepts the older
`.sanim` extension. Saving the script, an imported module,
or a data file refreshes the clip. Extend the clip if the animation gets longer.
Values exposed with [`reflect(...)`](../ebi/language.md#reflected-inputs) appear
in the inspector.

In GTK, pause playback, select the Ebi clip, and click a rendered element to
inspect its source location. In the CLI, use `shrimply ebi get --help` and
`shrimply ebi set --help` to inspect or change reflected parameters.

## Create media

Use **Add** at an empty point on the track. New items stop before the next
clip. [Video Generation](../compute/video-generation.md) and
[Text to Speech](../compute/text-to-speech.md) require a compute server.

## Record content

- **Screen Recording** on a video track opens the system capture picker and
  stops before the next clip on that track.
- **Microphone** on an audio track records from the default input.

Playback advances while recording. The clip starts at the original playhead
position.
