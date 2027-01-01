# Blender

데스크톱에서 Shrimply는 로컬에 설치된 Blender를 사용하여 타임라인에서 `.blend` 파일을 직접 검사하고 렌더링합니다. Blender 소스는 검사 또는 렌더링 전에 승인이 필요하며, 자세한 내용은 [소스 신뢰](../integrations.md#source-trust)를 참조하세요.

Blender 씬은 로컬 데스크톱 프로젝트에서만 작동하며 공유 [Project Server](../../servers/project-server.md) 프로젝트나 [웹 편집기](../web.md)와는 호환되지 않습니다. Blender는 로컬에서 실행되며 `.blend` 파일이 프로젝트 서버 외부의 텍스처, 링크된 라이브러리 및 기타 파일에 의존할 수 있으므로 공유 프로젝트에 추가하기 전에 Blender 씬을 미디어 파일로 렌더링하세요.

## 설정

macOS에서 Shrimply는 기본적으로 `/Applications/Blender.app/Contents/MacOS/Blender` 경로를 확인합니다. 다른 설치 버전을 선택하거나 Linux 및 Windows에서 Blender를 설정하려면 **설정 → 연동**을 열고 Blender 아래에서 **선택…**을 클릭한 다음 Blender 실행 파일을 선택하세요. 선택한 Blender 버전은 압축된 `.blend` 파일을 포함하여 사용하려는 `.blend` 파일을 지원해야 합니다.

## 타임라인에서 씬 사용하기

`.blend` 파일을 비디오 트랙으로 드래그하거나 **추가 → 미디어 가져오기…**를 선택하세요. 클립을 선택하면 인스펙터에서 씬(Scene), 뷰 레이어(View Layer), 카메라 및 미리보기 설정을 고를 수 있습니다.
