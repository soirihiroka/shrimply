# GitHub Copilot

Shrimply는 클립 인스펙터의 **소스** 탭에서 [속성 표현식](../../ebi/expressions.md)과 `.ebi` 파일을 편집할 때 GitHub Copilot 인라인 제안을 표시할 수 있습니다. 애니메이션을 보려면 **미리보기**를, 코드로 돌아가려면 **소스**를 선택하세요.

## 설정

1. **설정 → 통합 → GitHub Copilot**을 엽니다.
2. **설치** 버튼이 보이면 선택하여 npm에서 독립 실행형 [GitHub Copilot 언어 서버](https://github.com/github/copilot-language-server-release#readme)를 다운로드합니다. Shrimply가 다운로드를 검증하고 사용자 계정에 설치합니다. Shrimply가 이미 `PATH`에서 `copilot-language-server`를 찾을 수 있다면 이 단계를 건너뛸 수 있습니다.
3. **로그인**을 선택하고 열리는 GitHub 페이지에 Shrimply에 표시된 디바이스 코드를 입력하세요.

설치 프로그램은 x64 및 ARM64 아키텍처의 Linux, macOS, Windows를 지원합니다. Node.js, npm 또는 Bun이 설치되어 있지 않아도 실행됩니다.

Shrimply는 이후 실행 시 저장된 로그인 정보를 자동으로 복원합니다.

## 인라인 제안

로그인 상태를 유지한 채 제안을 켜거나 끄려면 **GitHub Copilot** 아래의 **인라인 제안** 토글을 사용하세요. 활성화되면 Shrimply는 활성 표현식 및 관련 Ebi 참조 텍스트, 또는 활성 Ebi 파일의 소스를 GitHub Copilot과 공유합니다.

제안은 줄 끝에 나타납니다:

- <kbd>Tab</kbd>: 제안 수락
- <kbd>Esc</kbd>: 제안 무시
- <kbd>Ctrl+Shift+Space</kbd>: 수동으로 제안 요청
