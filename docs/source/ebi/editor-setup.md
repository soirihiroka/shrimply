# Editor Setup (LSP, VS Code, Zed)

Use the Ebi language server for completion, signature help, diagnostics, formatting, and jump to definition in your editor.

## Prerequisites

Install Shrimply and enable its terminal CLI in
Preferences → External (macOS:
Settings → Integrations). Both extensions check `shrimply`
on `PATH`, `~/.local/bin/shrimply`, and standard macOS app locations before
falling back to standalone `ebi-lsp`.

### Live project values on hover

When using `shrimply ebi lsp`, hovering a `reflect(...)` input in a saved
`.ebi` file shows the resolved value for each matching clip in active
Shrimply project sessions. Projects in ancestor directories are discovered
automatically, or pass `--project /path/to/project.shrimp` explicitly.
Save the buffer to see live values.

## VS Code

The VS Code extension (`crates/ebi/editors/vscode`) provides `.ebi` TextMate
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
$ cd crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```

## Zed

The Zed extension (`crates/ebi/editors/zed`) connects directly to
`shrimply ebi lsp` over stdio. To point at a custom binary or project, add
to Zed's `settings.json`:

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
      "binary": { "path": "/absolute/path/to/shrimply" }
    }
  }
}
```

Build and install locally from the repository root:

```console
$ make -C crates/ebi/editors/zed target
$ make -C crates/ebi/editors/zed install
```

## Other LSP editors

Any editor with a standard stdio LSP client can run `shrimply ebi lsp` (or
a standalone `ebi-lsp` built with `make -C crates/ebi lsp-build`).
