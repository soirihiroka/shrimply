# 언어 서버

VS Code, Zed, Neovim 통합 기능은 `PATH`, `~/.local/bin/shrimply`, 그리고
표준 macOS 앱 경로에서 [Shrimply CLI](../../editor/cli.md)를 먼저 찾고,
없으면 `PATH`에 있는 독립 실행형 `ebi-lsp`를 대체로 사용합니다.

## 호버 시 실시간 프로젝트 값 표시

`shrimply ebi lsp`를 사용할 때, 저장된 `.ebi` 파일에서 `reflect(...)` 입력에
마우스를 올리면 활성 Shrimply 프로젝트 세션의 일치하는 각 클립에 대해 해석된 값을
보여 줍니다. 상위 디렉터리의 프로젝트는 자동으로 검색되며,
`--project /path/to/project.shrimplydb`를 명시적으로 전달할 수도 있습니다.
실시간 값을 보려면 버퍼를 저장하세요.

## 기타 LSP 에디터

표준 stdio LSP 클라이언트를 지원하는 모든 에디터에서 `shrimply ebi lsp`(또는
`make -C editor/crates/ebi lsp-build`로 빌드한 독립 실행형 `ebi-lsp`)를 실행할 수 있습니다.
