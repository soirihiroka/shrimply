# Zed

The Zed extension (`editor/crates/ebi/editors/zed`) connects to
`shrimply ebi lsp` over stdio.

## Setup

Build and install the extension from the repository root:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```

Install the [Shrimply CLI](../../editor/cli.md) or place standalone `ebi-lsp` on
`PATH`; see [Language Server](language-server.md).

## Configuration

To point at a custom executable or pin a `.shrimplydb` project context, add to Zed's
`settings.json`:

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
