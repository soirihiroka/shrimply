# Export

<span id="export-types"></span>

## Captions and plain text

| Format or option | Output |
| --- | --- |
| **YTT** | YouTube styling, placement, ruby, and timed spans. |
| **ASS** | Styling, placement, rotation, and timed reveals. Vertical text becomes horizontal. |
| **WebVTT** | Emphasis, ruby, in-cue timing, supported CSS, and placement. Rotated text becomes horizontal. |
| **SRT** | Text and emphasis. Ruby becomes `base (annotation)`. |
| **TXT** | Caption text with line breaks and blank lines between captions. |
| **Tracks** | Merge enabled tracks or export one file per track as `name-track-N.extension`. Blank captions are skipped. |

## Video and animation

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

Encoder availability depends on your build and device. H.264, H.265, and
AV1 also have software encoders. Android can use software MediaCodec
encoders for H.264 and H.265 when the device provides them.

## Audio

| Audio codec | Standalone audio files | Video containers |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | None | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | None | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16-bit) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

<span id="command-line-rendering"></span>
For terminal rendering, see [CLI](cli.md#render-a-project).
