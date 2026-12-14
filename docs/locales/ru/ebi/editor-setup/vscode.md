# VS Code

Расширение для VS Code (`editor/crates/ebi/editors/vscode`) обеспечивает подсветку синтаксиса `.ebi` на основе TextMate и подключается к `shrimply ebi lsp`.

* Дважды щёлкните по встроенной подсказке выведенного типа, чтобы вставить явную аннотацию `: Type`.
* Задайте `ebi.server.path`, чтобы переопределить путь к исполняемому файлу, или `ebi.server.arguments` (например, `["ebi", "lsp", "--project", "/path/to/project.shrimp"]`), чтобы закрепить контекст проекта. После изменения параметров сервера перезагрузите окно VS Code.
* Расширение отключено в недоверенных рабочих пространствах.

Чтобы собрать и установить VSIX локально:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```
