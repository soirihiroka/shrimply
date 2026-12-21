# VS Code

The VS Code extension (`editor/crates/ebi/editors/vscode`) provides `.ebi`
syntax highlighting and connects to `shrimply ebi lsp`. The extension is
disabled in untrusted workspaces.

## Setup

Build and install the VSIX locally:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```

Install the [Shrimply CLI](../../editor/cli.md) or place standalone `ebi-lsp` on
`PATH`; see [Language Server](language-server.md).

## Configuration and editing

- Double-click an inferred type inlay hint to insert its explicit `: Type`
  annotation.
- Set `ebi.server.path` to override the executable path, or
  `ebi.server.arguments` (such as
  `["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]`) to pin a project
  context, then reload the VS Code window.
