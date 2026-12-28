# VS Code

VS Code 확장(`editor/crates/ebi/editors/vscode`)은 `.ebi` 구문 강조를 제공하며 `shrimply ebi lsp`에 연결합니다. 신뢰할 수 없는 작업 영역에서는 이 확장이 비활성화됩니다.

## 설치

로컬에서 VSIX를 빌드하고 설치하세요:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```

[Shrimply CLI](../../editor/cli.md)를 설치하거나 독립형 `ebi-lsp`를 `PATH`에 배치하세요. [언어 서버](language-server.md)를 참고하세요.

## 구성 및 편집

- 추론된 타입 인레이 힌트를 두 번 클릭하면 명시적 `: Type` 어노테이션이 삽입됩니다.
- 실행 파일 경로를 재정의하려면 `ebi.server.path`를 설정하고, 프로젝트 컨텍스트를 고정하려면 `ebi.server.arguments`(예: `["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]`)를 설정한 뒤 VS Code 창을 다시 로드하세요.
