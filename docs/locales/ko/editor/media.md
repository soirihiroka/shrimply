# 미디어

## 파일 추가 및 지원 형식

파일을 [타임라인](timeline.md)이나 미디어 빈으로 드래그하거나, 트랙을 선택하고 **추가 → 미디어 가져오기…**(자막 트랙에서는 **자막 가져오기…**)를 선택하세요. 비디오 및 오디오 파일은 비디오나 오디오 트랙에, WebVTT 파일은 자막 트랙에 배치됩니다.

### 미디어 링크 붙여넣기

데스크톱에서 타임라인에 링크를 붙여넣고 **텍스트 붙여넣기** 또는 **미디어 붙여넣기** 를 선택합니다. 가져온 미디어에는 원본 URL이 저장됩니다. YouTube와 X는 컴퓨터에 설치된 [yt-dlp](https://github.com/yt-dlp/yt-dlp#update)를 사용합니다. 설치에 사용한 패키지 관리자로 업데이트하세요. Pixabay 페이지의 경우 브라우저에서 다운로드할 파일을 선택하세요.

### MKV 및 WebM 리먹싱

`.mkv` 또는 `.webm` 파일을 열면 같은 폴더의 새 `.mp4` 파일로 스트림을 무손실 복사하기 전에 확인을 요청합니다(기존 `.mp4` 파일은 절대 덮어쓰지 않습니다). 삽입 후 대화 상자에서 원본 파일을 유지할지 삭제할지 선택할 수 있으며, 기본값은 유지이고 취소하거나 실패해도 원본은 삭제되지 않습니다. 호환되지 않는 코덱, 첨부 파일 또는 VP9 알파 패킷이 포함된 파일은 리먹싱할 수 없습니다.

### 지원 형식

| 범주 | 형식 |
| --- | --- |
| 타임라인 비디오 컨테이너 | MP4 및 MOV |
| 리먹싱되는 비디오 입력 | MKV 및 WebM(가져올 때 무손실로 MP4로 복사) |
| 비디오 코덱 | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 및 사용 중인 GPU 백엔드의 FFmpeg 하드웨어 디코더가 지원하는 코덱 |
| 카메라 RAW(데스크톱 애드온) | [비자유 코덱](integrations/nonfree-codecs.md)을 통한 RED R3D(`.r3d`) 및 Blackmagic RAW(`.braw`) |
| 이미지 및 문서 | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG 및 PDF |
| 레이어 아트워크 | Photoshop(`.psd`) 및 Krita(`.kra`, 정적 또는 애니메이션) |
| 오디오 | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus 및 WAV |
| 자막 | WebVTT(`.vtt`) |
| 3D 콘텐츠 | OBJ, GLB, PLY 및 3D Gaussian Splatting |
| 절차적 및 외부 장면 | [Ebi](#ebi-clips)(`.ebi` / `.sanim`), [Blender](integrations/blender.md)(`.blend`) 및 [Manim](integrations/manim.md)(`.py`) |

다른 영상 편집기에서 프로젝트를 변환하려면 [가져오기](import.md)를 참고하세요. 생성된 음성, 비디오 및 오디오 클립은 [로컬 AI](integrations/local-ai.md)와 [Google AI](integrations/google-ai.md)를 참고하세요.

## Krita 및 레이어 이미지

PSD 및 `.kra` 클립은 인스펙터에서 개별 레이어 표시/숨기기 토글을 제공합니다. 애니메이션 `.kra` 파일은 마지막 프레임을 포함하여 Krita에 저장된 프레임 속도와 재생 범위를 사용합니다.

- 인스펙터에서 **Krita → 모드**를 열어 **비디오**(셀 드로잉, 불투명도 키프레임, 애니메이션 자유 변형 마스크 재생)와 **단일 프레임**(파일 저장 시 활성화된 프레임과 변형 마스크를 고정하면서 클립 길이와 레이어 토글 유지) 사이를 전환할 수 있습니다.
- Krita 오디오 링크는 무시됩니다(사운드트랙 파일은 별도로 오디오 트랙에 가져오세요). Warp, Cage, Liquify 및 Mesh 마스크는 지원되지 않습니다.

## Ebi 클립

`.ebi` 파일을 비디오 트랙으로 드래그하거나 **미디어 빈 → + → 새 Ebi 파일**에서 내장 스크립트를 만드세요(구형 `.sanim` 파일도 작동합니다). 스크립트, 가져온 모듈 또는 데이터 파일을 저장하면 클립이 자동으로 다시 로드됩니다.

- [`reflect(...)`](../ebi/variables.md#reflected-inputs)로 선언한 값은 효과 탭의 인스펙터 컨트롤로 표시되며, `export` / `sig` 값은 Signals 아래에서 클립 간에 연결됩니다(또는 `shrimply ebi get` 및 `shrimply ebi set`으로 제어 가능).
- 인스펙터에서 **소스**로 전환해 스크립트를 편집하고(**미리보기**를 전환해 독립 장면 재생), [스코프](index.md#scopes-and-audio-monitor)를 열어 실시간 Ebi 요소 트리를 검사하고 캔버스에서 요소를 선택하세요.
- 이름이 지정된 [`wait_until("cue", at=...)`](../ebi/animation.md#sync-with-narration) 큐는 클립 하단 가장자리에 표시됩니다. 타임라인에서 큐 마커를 가로로 드래그하거나(또는 인스펙터에서 타임스탬프 편집) 이후 큐를 밀지 않고 내레이션에 맞춰 멈춤 시점을 재조정할 수 있습니다.

## 3D 콘텐츠

`.obj`, `.glb`, `.ply` 또는 3D Gaussian Splatting 파일을 비디오 트랙으로 가져오거나 **추가 → 클립 추가… → 3D 장면**으로 빈 장면을 만드세요. `.obj` 장면에서는 [3D 장면 모디파이어](effects.md#modifier-catalog)를 통해 조명, 바닥면 및 3D 기본 도형을 추가할 수 있습니다. 다른 트랙의 실사 영상에 3D 카메라를 맞추려면 [3D 카메라 추적](integrations/local-ai.md#segmentation-tracking-and-ocr)을 참고하세요.

## 자막

자막 트랙을 추가하고 `.vtt` 파일을 드래그하거나(**추가 → 자막 가져오기…**), 수동으로 큐를 만들거나, [로컬 AI 음성 인식](integrations/local-ai.md#speech-and-voice)으로 오디오 트랙을 받아쓰기하세요.

- 자막 클립을 선택해 **텍스트**에서 내용과 쓰기 방향(가로, 세로 RTL, 세로 LTR, 회전 LTR, 회전 RTL)을 편집합니다.
- **효과**에서 클립별 레이아웃 및 모양 재정의(글꼴, 크기, 텍스트/배경 색상, 테두리 스타일)를 켜거나 끕니다.
- 프로젝트 전체 자막 글꼴 크기와 배경은 **설정 → 모양**에서, 트랙 언어 태그는 **트랙**에서, 자막 출력 옵션은 [내보내기](export.md#captions-and-plain-text)에서 설정하세요.
