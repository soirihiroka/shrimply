# Zed

Zed 확장(`editor/crates/ebi/editors/zed`)은 stdio를 통해 `shrimply ebi lsp`에
직접 연결합니다. 사용자 지정 바이너리나 프로젝트를 지정하려면 Zed의
`settings.json`에 다음을 추가하세요:

```json
{
  "languages": {
    "Ebi": {
      "language_servers": ["ebi-lsp"],
      "semantic_tokens": "full",
      "inlay_hints": { "enabled": true }
    }
  },
  "lsp": {
    "ebi-lsp": {
      "binary": {
        "path": "/absolute/path/to/shrimply",
        "arguments": ["ebi", "lsp", "--project", "/path/to/project.shrimp"]
      }
    }
  }
}
```

저장소 루트에서 로컬로 빌드하고 설치하려면 다음을 실행하세요:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```
