# 미디어

## 파일 추가 및 지원 형식

파일을 [타임라인](timeline.md)이나 미디어 빈으로 드래그하거나, 트랙을 선택하고 **추가 → 미디어 가져오기…**(자막 트랙에서는 **자막 가져오기…**)를 선택하세요. 비디오 및 오디오 파일은 비디오나 오디오 트랙에, WebVTT 파일은 자막 트랙에 배치됩니다.

### 미디어 링크 붙여넣기

데스크톱에서 타임라인에 YouTube 또는 X(Twitter) 비디오 링크나 직접 Pixabay 파일 링크를 붙여넣습니다. **텍스트 붙여넣기**는 재생 헤드 위치에 원본 텍스트를 삽입합니다. **미디어 붙여넣기**는 해당 위치에 파일 하나를 가져오고 미디어 빈의 **소스 URL**에 공개 링크를 기록합니다. 공유 프로젝트에서는 일반 동기화를 통해 가져온 파일이 업로드됩니다.

- **YouTube 및 X**는 PATH에 있는 [yt-dlp 실행 파일](https://github.com/yt-dlp/yt-dlp#installation)을 사용합니다. 특정 설치 경로를 사용하려면 **설정 → 연동 → yt-dlp**에 절대 경로를 입력하세요. Flatpak은 호스트에 설치된 버전을 사용합니다. 오디오와 비디오를 병합하려면 FFmpeg를 설치하세요. 완전한 YouTube 지원을 위해서는 Deno 또는 Node.js 같은 [yt-dlp-ejs 및 지원 런타임](https://github.com/yt-dlp/yt-dlp/wiki/EJS)을 설치하세요. 공식 yt-dlp 실행 파일에는 yt-dlp-ejs가 포함되어 있습니다. Shrimply는 개인 yt-dlp 설정 파일을 무시하고 단일 녹화 비디오를 가져옵니다.
- **Pixabay**는 `cdn.pixabay.com`의 직접 미디어 파일과 `pixabay.com/get/` 하위의 다운로드 링크를 지원합니다. Pixabay 항목 페이지는 미디어로 가져올 수 없습니다.

Shrimply는 YouTube 또는 X 미디어를 붙여넣을 때마다 설치된 yt-dlp를 실행합니다. 사이트가 변경되면 설치에 사용한 패키지 관리자로 [yt-dlp를 업데이트](https://github.com/yt-dlp/yt-dlp#update)하거나 공식 독립 실행형 바이너리의 경우 `yt-dlp -U`를 실행하세요. 동일한 Shrimply 버전을 계속 사용할 수 있습니다.

### MKV 및 WebM 리먹싱

MKV 및 WebM 파일은 타임라인에 바로 추가할 수 있습니다. 다른 편집기에서 [타임라인을 가져오면](interchange.md) Shrimply는 스트림을 호환되는 MP4 또는 MKV 파일로 복사합니다. 원본 파일은 그대로 유지됩니다. 복사 과정에서 트랙, 알파 채널 또는 보조 패킷 데이터가 손실될 경우 가져오기가 중지됩니다.

### 지원 형식

| 범주 | 형식 |
| --- | --- |
| 타임라인 비디오 컨테이너 | MP4, MOV, MKV, WebM |
| 비디오 코덱 | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 및 사용 중인 GPU 백엔드의 FFmpeg 하드웨어 디코더가 지원하는 코덱 |
| 카메라 RAW(데스크톱 애드온) | [비자유 코덱](integrations/nonfree-codecs.md)을 통한 RED R3D(`.r3d`) 및 Blackmagic RAW(`.braw`) |
| 이미지 및 문서 | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG 및 PDF |
| 레이어 아트워크 | Photoshop(`.psd`) 및 Krita(`.kra`, 정적 또는 애니메이션) |
| 오디오 | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus 및 WAV |
| 자막 | WebVTT(`.vtt`) |
| 3D 콘텐츠 | OBJ, GLB, PLY 및 3D Gaussian Splatting |
| 절차적 및 외부 장면 | [Ebi](#ebi-clips)(`.ebi` / `.sanim`), [Blender](integrations/blender.md)(`.blend`) 및 [Manim](integrations/manim.md)(`.py`) |

다른 영상 편집기에서 프로젝트를 변환하려면 [가져오기](interchange.md)를 참고하세요. 생성된 음성, 비디오 및 오디오 클립은 [로컬 AI](integrations/local-ai.md)와 [Google AI](integrations/google-ai.md)를 참고하세요.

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

`.obj`, `.glb`, `.ply` 또는 3D Gaussian Splatting 파일을 비디오 트랙으로 가져오거나 **추가 → 클립 추가… → 3D 장면**으로 빈 씬을 만듭니다. `.obj` 씬에서는 [3D 씬 모디파이어](effects.md#modifier-catalog)를 통해 조명, 바닥면 및 3D 프리미티브를 추가할 수 있습니다. 다른 트랙의 실사 영상에 3D 카메라를 맞추려면 [3D 카메라 트래킹](integrations/local-ai.md#segmentation-tracking-and-ocr)을 참조하세요.

3D 씬 클립을 선택하고 **렌더 스타일 → 장면 렌더러**를 열어 미리보기 및 내보내기에서 Shrimply가 씬을 그리는 방식을 선택합니다. **레이 트레이싱**이 기본값입니다. 모든 카메라 유형, 환경 조명, 바닥면, 그림자, 반사 및 PBR, 툰, 깊이 셰이더를 지원합니다.

원근 또는 직교 카메라를 사용할 때 깊이 테스트가 적용된 메시, 3D 도형 및 3D 텍스트에는 **래스터화**를 선택할 수 있습니다. 이 모드는 디퓨즈 조명, 버텍스 컬러 및 베이스 컬러 텍스처를 사용합니다. 트래킹된 카메라의 경우 클립 전체에서 투영 방식이 원근으로 유지되어야 합니다. 저장된 레이 트레이싱 설정을 복원하려면 **레이 트레이싱**으로 다시 전환하세요.

## 자막

자막 트랙을 추가하고 `.vtt` 파일을 드래그하거나(**추가 → 자막 가져오기…**), 수동으로 큐를 만들거나, [로컬 AI 음성 인식](integrations/local-ai.md#speech-and-voice)으로 오디오 트랙을 받아쓰기하세요.

- 자막 클립을 선택해 **텍스트**에서 내용과 쓰기 방향(가로, 세로 RTL, 세로 LTR, 회전 LTR, 회전 RTL)을 편집합니다.
- **효과**에서 클립별 레이아웃 및 모양 재정의(글꼴, 크기, 텍스트/배경 색상, 테두리 스타일)를 켜거나 끕니다.
- 프로젝트 전체 자막 글꼴 크기와 배경은 **설정 → 외관**에서, 트랙 언어 태그는 **트랙**에서, 자막 출력 옵션은 [내보내기](export.md#captions-and-plain-text)에서 설정하세요.
