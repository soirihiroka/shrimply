# Export

Click **Export** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) in the header bar to render
the timeline to video, animation, audio, or subtitle files.

## Editable timelines

On desktop, choose a format under **Export → File type** to keep editing in
another app. Shrimply exports the cuts, gaps and source trims of local media
on the main timeline. The files link to the original media, so send the
source files separately and relink them if you move them.

Use normal-speed clips trimmed to their source length. Effects, transitions,
titles, captions, generators and nested sequences are omitted.

- **Final Cut Pro 7 XML** (`.xml`) — Adobe Premiere Pro, DaVinci Resolve
- **Final Cut Pro XML** (`.fcpxml`) — Final Cut Pro
- **OpenTimelineIO** (`.otio`) — DaVinci Resolve, Kdenlive
- **CMX 3600 EDL** (`.edl`) — Picture cuts on one enabled video track, up to
  999 events. Set the receiving editor to the same frame rate (23.976, 24,
  25, 29.97 or 30 fps) and use non-drop timecode. Audio is omitted.

<span id="export-types"></span>

## Video and animation

All video codecs except GIF, Animated PNG, PNG, QuickTime Animation, and FFV1
require even canvas width and height (divisible by 2).

| Video codec | Containers | Hardware encoders | Transparency |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux and Windows), Intel Quick Sync and AMD AMF (Windows), VA-API (AMD and Intel on Linux), VideoToolbox (macOS), MediaCodec (Android), WebCodecs (Web) | No |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux and Windows), Intel Quick Sync and AMD AMF (Windows), WebCodecs (Web) | No |
| VP8 | MKV, WebM, AVI | CPU (plus WebCodecs where supported) | MKV and WebM (desktop) |
| VP9 | MP4, MKV, WebM, AVI | CPU (plus WebCodecs where supported) | MKV and WebM (desktop) |
| ProRes | MOV, MKV, AVI | CPU only | 4444 and 4444 XQ profiles |
| PNG | MOV, MKV, AVI | CPU only | Yes |
| QuickTime Animation | MOV | CPU only | Yes |
| FFV1 | MP4, MOV, MKV, AVI | CPU only | Yes |
| Animated PNG | APNG | CPU only | Yes |
| GIF | GIF | CPU only | Background Alpha below `128` |

H.264, H.265, and AV1 also include CPU fallback encoders on desktop, and Android
can fall back to software MediaCodec encoders when provided by the device. In
the [Web editor](web.md), the export dialog validates resolution and frame rate
against the browser's WebCodecs capabilities before encoding.

### Single-frame export

To capture a still PNG at the current playhead without opening the Export
dialog, right-click a video clip or video track on the timeline and choose
**Copy Frame** or **Save Frame…**.

## Audio

To export selected audio clips directly, right-click them on the timeline and
choose **Export Audio…**, or choose an audio-only format in the main **Export**
dialog:

| Audio codec | Standalone audio files | Video containers |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | None | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | None | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16-bit) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

## Captions and plain text

Video containers can embed subtitle streams directly (`MOV_TEXT` in MP4/MOV,
`WebVTT` in WebM, `SubRip` in MKV), or you can export standalone caption files:

| Format or option | Output |
| --- | --- |
| YTT | YouTube styling, placement, ruby annotations, and timed spans. |
| ASS | Styling, placement, rotation, and timed reveals (vertical text becomes horizontal). |
| WebVTT | Emphasis, ruby, in-cue timing, supported CSS, and placement (rotated text becomes horizontal). |
| SRT | Text and emphasis (ruby becomes `base (annotation)`). |
| TXT | Plain text with line breaks and blank lines between cues. |
| Tracks | Merge enabled tracks into one file or export `name-track-N.ext` per track (blank cues are skipped). |

<span id="command-line-rendering"></span>
For headless terminal rendering, see [CLI](cli.md#render-a-project).
