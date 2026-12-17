# 내보내기

헤더 막대에서 **내보내기**(<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>)를 클릭해 타임라인을 비디오, 애니메이션, 오디오 또는 자막 파일로 렌더링하세요.

## 편집 가능한 타임라인

데스크톱에서 **내보내기 → 파일 형식**을 열고 타임라인 형식을 선택하세요. 원본 파일을 타임라인과 함께 보관하고 파일을 이동하면 다시 연결하세요.

컷과 로컬 미디어 링크를 내보냅니다. 효과, 제목, 자막, 중첩 시퀀스는 제외됩니다.

- **Final Cut Pro 7 XML** (`.xml`) — Adobe Premiere Pro, DaVinci Resolve
- **Final Cut Pro XML** (`.fcpxml`) — Final Cut Pro
- **OpenTimelineIO** (`.otio`) — DaVinci Resolve, Kdenlive
- **CMX 3600 EDL** (`.edl`) — 영상 컷만 내보냅니다. 비디오 트랙 하나만 활성화하세요. 오디오와 효과는 제외됩니다.

<span id="export-types"></span>

## 비디오 및 애니메이션

GIF, Animated PNG, PNG, QuickTime Animation 및 FFV1을 제외한 모든 비디오 코덱은 캔버스 너비와 높이가 짝수(2로 나누어떨어지는 값)여야 합니다.

| 비디오 코덱 | 컨테이너 | 하드웨어 인코더 | 투명도 |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC(Linux 및 Windows), VA-API(Linux의 AMD 및 Intel), VideoToolbox(macOS), MediaCodec(Android), WebCodecs(웹) | 아니요 |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC(Linux 및 Windows), WebCodecs(웹) | 아니요 |
| VP8 | MKV, WebM, AVI | CPU(지원되는 환경에서는 WebCodecs 포함) | MKV 및 WebM(데스크톱) |
| VP9 | MP4, MKV, WebM, AVI | CPU(지원되는 환경에서는 WebCodecs 포함) | MKV 및 WebM(데스크톱) |
| ProRes | MOV, MKV, AVI | CPU 전용 | 4444 및 4444 XQ 프로파일 |
| PNG | MOV, MKV, AVI | CPU 전용 | 예 |
| QuickTime Animation | MOV | CPU 전용 | 예 |
| FFV1 | MP4, MOV, MKV, AVI | CPU 전용 | 예 |
| Animated PNG | APNG | CPU 전용 | 예 |
| GIF | GIF | CPU 전용 | 배경 알파 `128` 미만 |

H.264, H.265 및 AV1에는 데스크톱용 CPU 폴백 인코더도 포함되어 있으며, Android에서는 기기가 지원하는 경우 소프트웨어 MediaCodec 인코더로 폴백할 수 있습니다. [웹 에디터](web.md)에서는 인코딩 전에 내보내기 대화 상자가 해상도와 프레임 속도를 브라우저의 WebCodecs 기능과 대조하여 검증합니다.

### 단일 프레임 내보내기

내보내기 대화 상자를 열지 않고 현재 재생 헤드 위치의 정지 PNG를 캡처하려면, 타임라인에서 비디오 클립이나 비디오 트랙을 마우스 오른쪽 버튼으로 클릭하고 **프레임 복사** 또는 **프레임 저장…**을 선택하세요.

## 오디오

선택한 오디오 클립을 직접 내보내려면 타임라인에서 해당 클립을 마우스 오른쪽 버튼으로 클릭하고 **오디오 내보내기…**를 선택하거나, 기본 **내보내기** 대화 상자에서 오디오 전용 형식을 선택하세요.

| 오디오 코덱 | 독립형 오디오 파일 | 비디오 컨테이너 |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | 없음 | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | 없음 | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16-bit) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

## 자막 및 일반 텍스트

비디오 컨테이너에 자막 스트림을 직접 포함할 수 있으며(MP4/MOV에서는 `MOV_TEXT`, WebM에서는 `WebVTT`, MKV에서는 `SubRip`), 독립형 자막 파일로도 내보낼 수 있습니다.

| 형식 또는 옵션 | 출력 |
| --- | --- |
| YTT | YouTube 스타일, 배치, 루비 주석 및 시간 지정 스팬. |
| ASS | 스타일, 배치, 회전 및 시간 지정 표시(세로 텍스트는 가로로 변환됨). |
| WebVTT | 강조, 루비, 큐 내부 타이밍, 지원되는 CSS 및 배치(회전된 텍스트는 가로로 변환됨). |
| SRT | 텍스트 및 강조(루비는 `base (annotation)` 형식으로 변환됨). |
| TXT | 큐 사이에 줄 바꿈과 빈 줄이 포함된 일반 텍스트. |
| 트랙 | 활성화된 트랙을 하나의 파일로 병합하거나 트랙당 `name-track-N.ext`로 내보냅니다(빈 큐는 건너뜀). |

<span id="command-line-rendering"></span>
헤드리스 터미널 렌더링에 대해서는 [CLI](cli.md#render-a-project)를 참고하세요.
