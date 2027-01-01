# Zed

A extensão do Zed (`editor/crates/ebi/editors/zed`) conecta-se a `shrimply ebi lsp` via stdio.

## Instalação

Compile e instale a extensão a partir da raiz do repositório:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```

Instale a [CLI do Shrimply](../../editor/cli.md) ou coloque o executável autônomo `ebi-lsp` no `PATH`; veja [Servidor de linguagem](language-server.md).

## Configuração

Para apontar para um executável personalizado ou fixar um contexto de projeto `.shrimplydb`, adicione ao `settings.json` do Zed:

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
