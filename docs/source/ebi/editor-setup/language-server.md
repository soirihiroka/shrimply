# Language Server

The VS Code, Zed, and Neovim integrations check for the
[Shrimply CLI](../../editor/cli.md) on `PATH`, `~/.local/bin/shrimply`, and
standard macOS app locations before falling back to standalone `ebi-lsp` on
`PATH`.

## Live project values on hover

When using `shrimply ebi lsp`, hovering a `reflect(...)` input in a saved
`.ebi` file shows the resolved value for each matching clip in active
Shrimply project sessions. Projects in ancestor directories are discovered
automatically, or pass `--project /path/to/project.shrimplydb` explicitly.
Save the buffer to see live values.

## Other LSP editors

Any editor with a standard stdio LSP client can run `shrimply ebi lsp` (or
a standalone `ebi-lsp` built with `make -C editor/crates/ebi lsp-build`).
