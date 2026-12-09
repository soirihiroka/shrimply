# VS Code

The VS Code extension (`editor/crates/ebi/editors/vscode`) provides `.ebi` TextMate
syntax highlighting and connects to `shrimply ebi lsp`.

* Double-click an inferred type inlay hint to insert its explicit `: Type`
  annotation.
* Set `ebi.server.path` to override the executable path, or
  `ebi.server.arguments` (for example
  `["ebi", "lsp", "--project", "/path/to/project.shrimp"]`) to pin a
  project context. Reload the VS Code window after changing server settings.
* The extension is disabled in untrusted workspaces.

To build and install the VSIX locally:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```
