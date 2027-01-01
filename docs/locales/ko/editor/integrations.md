# 연동

**설정 → 연동**에서 외부 애플리케이션, AI 백엔드, 카메라 RAW 디코더 및 코드 자동 완성을 구성합니다(`PATH`에 `shrimply`와 `ebi`를 설치하려면 [CLI](cli.md)를 참조하세요):

- [미디어 링크 붙여넣기](media.md#pasting-media-links)를 사용하면 yt-dlp로 YouTube 및 X에서 가져오거나 직접 Pixabay 파일 링크를 가져올 수 있습니다.
- [Blender](integrations/blender.md): 비디오 트랙에서 `.blend` 씬을 직접 렌더링하고 인스펙터에서 씬, 뷰 레이어 및 카메라를 선택합니다(로컬 데스크톱 프로젝트 전용; [Project Server](../servers/project-server.md)와 호환되지 않음).
- [Manim](integrations/manim.md): 타임라인에서 ManimGL Python 씬을 실행하고 매개변수를 인스펙터 컨트롤로 노출합니다(로컬 데스크톱 프로젝트 전용; [Project Server](../servers/project-server.md)와 호환되지 않음).
- [비자유 코덱](integrations/nonfree-codecs.md): 데스크톱에서 RED R3D(`.r3d`) 및 Blackmagic RAW(`.braw`) 클립을 디코딩합니다.
- [로컬 AI](integrations/local-ai.md): 자체 호스팅 [추론 서버](../servers/compute-server.md)를 통한 음성 받아쓰기 및 합성, 음성 변환, 비디오 및 오디오 생성, SAM 2 세그멘테이션, 3D 카메라 트래킹 및 미리보기 OCR을 지원합니다.
- [Google AI](integrations/google-ai.md): Google AI API 키를 사용한 클라우드 비디오 및 오디오 생성을 지원합니다.
- [GitHub Copilot](integrations/copilot.md): 소스 편집기에서 [속성 표현식](../ebi/expressions.md) 및 `.ebi` 파일에 대한 인라인 자동 완성을 제공합니다.

## 소스 신뢰

Blender 및 Manim 파일은 사용자 계정의 권한으로 코드를 실행하므로, Shrimply는 신뢰할 수 없는 경로를 검사하거나 렌더링하기 전에 승인을 요청합니다.

- **N개 파일 신뢰**는 이후 편집에서도 해당 정확한 파일 경로를 승인합니다.
- **N개 폴더 신뢰**는 새로 생성된 파일을 포함하여 해당 폴더 아래의 모든 항목을 승인합니다.

승인 내역은 `.shrimplydb` 프로젝트 파일이 아니라 **설정 → 신뢰**(신뢰할 수 있는 소스)에 저장되며, 신뢰된 경로 밖으로 파일을 이동하면 다시 확인 메시지가 표시됩니다. 신뢰는 해당 파일이 가져오거나 실행하는 모든 항목에 적용됩니다. 샌드박스가 아니므로 직접 관리하거나 신뢰할 수 있는 파일만 승인하세요.

[Ebi](../ebi/quickstart.md)(`.ebi`) 씬은 외부 프로그램을 실행하지 않고 Ebi의 제한된 인터프리터 내부에서 실행됩니다.
