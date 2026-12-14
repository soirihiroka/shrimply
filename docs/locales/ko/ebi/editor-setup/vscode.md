# VS Code

VS Code 확장(`editor/crates/ebi/editors/vscode`)은 `.ebi` TextMate
구문 강조를 제공하며 `shrimply ebi lsp`에 연결합니다.

* 추론된 타입 인레이 힌트를 두 번 클릭하면 명시적 `: Type` 어노테이션이
  삽입됩니다.
* 실행 파일 경로를 재정의하려면 `ebi.server.path`를 설정하고, 프로젝트 컨텍스트를
  고정하려면 `ebi.server.arguments`(예:
  `["ebi", "lsp", "--project", "/path/to/project.shrimp"]`)를 설정하세요.
  서버 설정을 변경한 후에는 VS Code 창을 다시 로드하세요.
* 신뢰할 수 없는 작업 영역에서는 이 확장이 비활성화됩니다.

로컬에서 VSIX를 빌드하고 설치하려면 다음을 실행하세요:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```
