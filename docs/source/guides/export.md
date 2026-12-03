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

## Video and GIF

Choose **MP4** or **MKV** for H.264 or H.265, **WebM** for VP9, or **GIF**
for an animated image. Opus at 192 kbps is the default for standalone audio
and video soundtracks. MP4 and MKV also offer AAC.

For H.264 and H.265, the export form lists the encoder with the format and
defaults to hardware when available. Choose **H.264 (x264 CPU)** or **H.265 (x265 CPU)**
to use software encoding. **GIF (Software)** always uses the CPU encoder.
Android also lists **MediaCodec HW** and **MediaCodec CPU** for each codec
the device provides. All paths use the editor's renderer for compositing. See [Linux](../linux.md), [macOS](../macos.md), or [Windows](../windows.md) for system
requirements.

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
  MP4, Matroska (`.mkv`), or GIF.
* `--container mp4|mkv|gif`: select the container explicitly. If the output
  has no extension, append the matching extension. Conflicting extensions fail.
* `--codec h264|h265|h264-cpu|h265-cpu|gif`: select a video format.
  `h264` and `h265` prefer hardware when available. GIF requires a GIF container.
* `--fps RATE`: override the output frame rate with an integer, decimal,
  or fraction such as `30000/1001`.
* `--video-bitrate KBPS`: set the video bitrate using bitrate-based encoding.
* `--audio-encoder shrimply-aac|aac|opus`: select the audio encoder
  (defaults to `opus`). macOS also accepts `audiotoolbox-aac`.
* `--audio-bitrate KBPS` and `--audio-sample-rate HZ`: set audio encoding
  parameters. GIF ignores audio parameters.
* `--overwrite`: allow replacing an existing output file. Otherwise the
  command fails if the destination already exists. The project and source
  assets cannot be used as output destinations.

The command waits until export completes, prints progress and errors to
standard error, and publishes the finished file through a temporary file.
Exit status is `0` for success, `1` for a loading or rendering failure,
and `2` for invalid arguments. Use `--` before a project path that begins
with a hyphen. Quote paths containing spaces.
