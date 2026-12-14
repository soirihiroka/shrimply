# Blender

데스크톱에서 Shrimply는 로컬에 설치된 Blender를 사용하여 `.blend` 파일을 읽고 렌더링합니다. macOS의 기본 실행 파일 경로는 `/Applications/Blender.app/Contents/MacOS/Blender`입니다. 다른 설치 버전을 사용하거나 다른 플랫폼에서 Blender를 구성하려면 애플리케이션 메뉴를 열고 설정 → 통합을 선택하세요. **Blender** 아래에서 **선택…**을 클릭하고 Blender 실행 파일을 선택하세요. Shrimply는 선택한 실행 파일을 확인하고 이후 프로젝트를 위해 기억합니다.

Blender는 압축된 `.blend` 파일을 포함하여 파일 메타데이터를 직접 읽습니다. 구성된 Blender 설치 버전은 해당 파일의 버전을 지원해야 합니다. Blender가 파일을 열 수 없으면 가져오기 시 오류가 보고됩니다.

Blender를 선택한 후에는 추가 → 미디어 가져오기…를 사용하여 `.blend` 파일을 비디오 트랙으로 가져오거나 타임라인으로 드래그하세요. 항목을 선택하면 인스펙터에서 씬(Scene), 뷰 레이어(View Layer), 카메라 및 미리보기 설정을 선택할 수 있습니다.

Blender 소스는 메타데이터 검사 또는 렌더링 전에 승인이 필요합니다. 파일 및 폴더 신뢰 설정은 [소스 신뢰](../integrations.md#source-trust)를 참조하세요.
