# Zed

Расширение для Zed (`editor/crates/ebi/editors/zed`) подключается к `shrimply ebi lsp` через stdio.

## Установка

Соберите и установите расширение из корня репозитория:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```

Установите [Shrimply CLI](../../editor/cli.md) или поместите автономный `ebi-lsp` в `PATH`; см. [Языковой сервер](language-server.md).

## Настройка

Чтобы указать собственный исполняемый файл или закрепить контекст проекта `.shrimplydb`, добавьте в `settings.json` редактора Zed:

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
