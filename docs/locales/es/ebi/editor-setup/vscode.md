# VS Code

La extensión de VS Code (`editor/crates/ebi/editors/vscode`) proporciona resaltado de sintaxis
TextMate para `.ebi` y se conecta a `shrimply ebi lsp`.

* Haz doble clic en una pista integrada (*inlay hint*) de tipo inferido para insertar su anotación explícita `: Type`.
* Establece `ebi.server.path` para sobrescribir la ruta del ejecutable, o
  `ebi.server.arguments` (por ejemplo
  `["ebi", "lsp", "--project", "/path/to/project.shrimp"]`) para fijar un
  contexto de proyecto. Recarga la ventana de VS Code tras cambiar los ajustes del servidor.
* La extensión está deshabilitada en espacios de trabajo no confiables.

Para compilar e instalar el archivo VSIX localmente:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```
