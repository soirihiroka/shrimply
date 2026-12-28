# VS Code

Расширение для VS Code (`editor/crates/ebi/editors/vscode`) обеспечивает подсветку синтаксиса `.ebi` и подключается к `shrimply ebi lsp`. Расширение отключено в недоверенных рабочих пространствах.

## Установка

Соберите и установите VSIX локально:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```

Установите [Shrimply CLI](../../editor/cli.md) или поместите автономный `ebi-lsp` в `PATH`; см. [Языковой сервер](language-server.md).

## Настройка и редактирование

- Дважды щёлкните по встроенной подсказке выведенного типа, чтобы вставить явную аннотацию `: Type`.
- Задайте `ebi.server.path`, чтобы переопределить путь к исполняемому файлу, или `ebi.server.arguments` (например, `["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]`), чтобы закрепить контекст проекта, затем перезагрузите окно VS Code.
