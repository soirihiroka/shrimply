# Zed

Zed 확장(`editor/crates/ebi/editors/zed`)은 stdio를 통해 `shrimply ebi lsp`에 연결합니다.

## 설치

저장소 루트에서 확장을 빌드하고 설치하세요:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```

[Shrimply CLI](../../editor/cli.md)를 설치하거나 독립형 `ebi-lsp`를 `PATH`에 배치하세요. [언어 서버](language-server.md)를 참고하세요.

## 구성

사용자 지정 실행 파일을 가리키거나 `.shrimplydb` 프로젝트 컨텍스트를 고정하려면 Zed의 `settings.json`에 다음을 추가하세요:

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
        "arguments": ["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]
      }
    }
  }
}
```
