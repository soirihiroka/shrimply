# VS Code

La extensión de VS Code (`editor/crates/ebi/editors/vscode`) proporciona resaltado de sintaxis para `.ebi` y se conecta a `shrimply ebi lsp`. La extensión está deshabilitada en espacios de trabajo no confiables.

## Instalación

Compila e instala el archivo VSIX localmente:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```

Instala la [CLI de Shrimply](../../editor/cli.md) o coloca el ejecutable independiente `ebi-lsp` en `PATH`; consulta [Servidor de lenguaje](language-server.md).

## Configuración y edición

- Haz doble clic en una pista integrada (*inlay hint*) de tipo inferido para insertar su anotación explícita `: Type`.
- Establece `ebi.server.path` para sobrescribir la ruta del ejecutable, o `ebi.server.arguments` (como `["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]`) para fijar un contexto de proyecto, y luego recarga la ventana de VS Code.
