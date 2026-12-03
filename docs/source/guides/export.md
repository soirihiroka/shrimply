# Export

## Export types

Choose **File type** at the top of the export dialog to export video, audio, or
subtitles. On Android, **Save As…** in Project options copies the project folder.

## Captions and plain text

Choose YouTube captions (YTT), Advanced SubStation Alpha (ASS), SubRip (SRT),
WebVTT (VTT), or plain text (TXT) to export subtitles separately. Merge the
enabled caption tracks into one file, or write each track on its own. Separate
files are named `name-track-N.extension`.

Captions are ordered by start time. Disabled tracks and blank captions are
skipped. Shrimply asks before replacing an existing file. If there is nothing
to export, it stops and writes no file.

TXT is the caption text, with a blank line between captions. Line breaks stay.
Ruby is dropped and the base text stays.

YTT keeps YouTube styling, placement, ruby, and timed spans.

ASS keeps emphasis, fonts, size, colors, opacity, placement, rotation, and
timed text reveals. Outlines and shadows stand in for edge effects. A
background box wins over an outline. The file uses the project canvas size
and a 32-pixel base font scaled by each caption's font scale.

VTT keeps emphasis, ruby, in-cue timestamps, supported CSS styling, and
horizontal or vertical placement.

SRT keeps emphasis and the text. Ruby is written as `base (annotation)`.
Layout and timed spans are dropped.

Vertical text in ASS, and rotated text in VTT, is written horizontally.
Overlapping captions stay as separate cues.

## Video and animation

Choose a **File type** first. The export form shows the video and audio
codecs available for that container. MP4 supports VP9 and AV1 alongside H.264
and H.265. WebM supports VP8, VP9, and AV1. AV1 requires an available encoder.
MOV adds ProRes, PNG, and QuickTime Animation. AVI supports FFV1 among its
codec choices. Opus defaults to 192 kbps where the container supports it.
MOV and AVI default to PCM audio.

Use **Transparent background** with VP8 or VP9 in WebM and MKV, FFV1 in MP4,
MOV, MKV, and AVI, PNG or ProRes 4444 and 4444 XQ in MOV, MKV, and AVI, and
QuickTime Animation in MOV. APNG preserves partial transparency and can loop.
GIF has controls for background alpha, palette size, and looping.

For H.264 and H.265, the export form lists the encoder with the format and
defaults to hardware when available. Choose **H.264 (x264 CPU)** or **H.265 (x265 CPU)**
to use software encoding. **GIF (Software)** always uses the CPU encoder.
Android also lists **MediaCodec HW** and **MediaCodec CPU** for each codec
the device provides. All paths use the editor's renderer for compositing. See [Linux](../linux.md), [macOS](../macos.md), or [Windows](../windows.md) for system
requirements.

The selected encoder determines its rate controls. x264 and x265 offer both
Constant QP and CRF. NVENC offers Constant QP and Target Quality for VBR.
VP8 uses a target bitrate in constrained-quality mode. VP9 offers CRF with
no target bitrate. Opus offers VBR, constrained VBR, and CBR. MP3 lists the
bitrates it can encode at the offered sample rates. PCM and FLAC have no
target bitrate setting.

## Command-line rendering

Render a saved project without opening the launcher or editor:

```console
$ shrimply render project.shrimp -o video.mp4
$ shrimply render project.shrimp -o video.mkv --codec h265 --fps 30000/1001
$ shrimply render project.shrimp -o animation.gif
$ shrimply render --help
```

The Qt and macOS applications accept the same commands through `shrimply`
(`shrimply.exe` on Windows). Use the executable inside the application bundle
on macOS: `Shrimply.app/Contents/MacOS/shrimply`.

Rendering uses the saved file, including when the project is open in another
process. Unsaved editor changes are excluded. Supported inputs are `.shrimp`,
`.sjson`, and legacy `.json` projects. Convert OTIO and Kdenlive timelines
in the editor first. Projects that need frame-grid repair must also be opened
and saved in the editor first. Blender and Manim sources must already be
approved through Shrimply's source trust controls.

The output keeps the project dimensions and frame rate. The default video
codec for MP4 and MKV is H.265 at 10,000 Kbps, with Opus audio at 48,000 Hz
and 192 Kbps.
Rendering requires the same GPU and media support as editor export.

Options:

* `-o PATH` or `--output PATH`: required destination. Its extension selects
  MP4, MOV, Matroska (`.mkv`), WebM, AVI, GIF, or APNG.
* `--container mp4|mov|mkv|webm|avi|gif|apng`: select the container explicitly. If the output
  has no extension, append the matching extension. Conflicting extensions fail.
* `--codec CODEC`: select an available codec, such as `h264`, `h265`, `vp8`,
  `vp9`, `av1`, `prores`, `png`, `qtrle`, or `ffv1`. `h264` and `h265`
  prefer hardware when available. `h264-cpu` and `h265-cpu` select software.
* `--fps RATE`: override the output frame rate with an integer, decimal,
  or fraction such as `30000/1001`.
* `--video-bitrate KBPS`: set the video bitrate using bitrate-based encoding.
* `--audio-encoder CODEC`: select an audio codec allowed by the container.
  Choices include `opus`, `shrimply-aac`, `aac`, `pcm`, `flac`, `mp3`, and
  `vorbis`. macOS also accepts `audiotoolbox-aac`.
* `--audio-bitrate KBPS` and `--audio-sample-rate HZ`: set audio encoding
  parameters. GIF and APNG have no audio track.
* `--overwrite`: allow replacing an existing output file. Otherwise the
  command fails if the destination already exists. The project and source
  assets cannot be used as output destinations.

The command waits until export completes, prints progress and errors to
standard error, and publishes the finished file through a temporary file.
Exit status is `0` for success, `1` for a loading or rendering failure,
and `2` for invalid arguments. Use `--` before a project path that begins
with a hyphen. Quote paths containing spaces.
