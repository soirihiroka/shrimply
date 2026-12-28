# Neovim

Neovim 통합 기능은 `.ebi` 및 레거시 `.sanim` 파일을 지원합니다. Neovim 0.11 이상과
내장 LSP 클라이언트를 사용합니다.

## 설정

Shrimply 저장소를 클론하고 체크아웃한 절대 경로를 사용하여 다음 내용을
`init.lua`에 추가하세요.

```lua
vim.opt.runtimepath:prepend('/path/to/shrimply/editor/crates/ebi/editors/neovim')
vim.lsp.enable('ebi')
```

이 줄들은 `init.lua`의 명시적인 `filetype on` 또는
`filetype plugin indent on` 명령보다 앞에 배치하세요.

[Shrimply CLI](../../editor/cli.md)를 설치하거나 독립 실행형 `ebi-lsp`를 `PATH`에
추가하세요. 독립 실행형 빌드 명령과 실시간 프로젝트 값에 대해서는
[언어 서버 설정](language-server.md)을 참고하세요. Ebi 파일을 열고
`:checkhealth vim.lsp`를 실행하여 서버가 연결되었는지 확인하세요.

실행 명령을 재정의하려면 `vim.lsp.enable('ebi')` 앞에 다음 내용을 추가하세요.
Shrimply가 저장된 각 파일로부터 프로젝트를 자동으로 찾도록 하려면 `--project`와
그 경로를 생략하세요.

```lua
vim.lsp.config('ebi', {
  cmd = { '/path/to/shrimply', 'ebi', 'lsp', '--project', '/path/to/project.shrimplydb' },
})
```

사용자 지정 위치에 있는 독립 실행형 실행 파일을 사용하려면
`cmd = { '/path/to/ebi-lsp' }`를 사용하세요.

## 편집

Ebi 버퍼는 `#` 주석과 4칸 들여쓰기를 사용합니다. 언어 서버는 시맨틱 강조 및
진단 기능을 제공합니다. 호버 정보를 보려면 `K`를 누르고, 입력(Insert) 모드에서
자동 완성을 사용하려면 `Ctrl-X Ctrl-O`를 누르세요. 정의로 이동하려면
`:lua vim.lsp.buf.definition()`을, 버퍼 서식을 지정하려면
`:lua vim.lsp.buf.format()`을 사용하세요. 현재 버퍼에 추론된 타입 힌트를 표시하려면
`:lua vim.lsp.inlay_hint.enable(true, { bufnr = 0 })`을 실행하세요.
