# Zed

Расширение для Zed (`editor/crates/ebi/editors/zed`) подключается напрямую к `shrimply ebi lsp` через stdio. Чтобы указать пользовательский бинарный файл или проект, добавьте в `settings.json` редактора Zed:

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

Сборка и локальная установка из корня репозитория:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```
