# Zed

L’extension Zed (`editor/crates/ebi/editors/zed`) se connecte à `shrimply ebi lsp` via stdio.

## Installation

Compilez et installez l’extension depuis la racine du dépôt :

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```

Installez la [CLI de Shrimply](../../editor/cli.md) ou placez l’exécutable autonome `ebi-lsp` dans `PATH` ; voir [Serveur de langage](language-server.md).

## Configuration

Pour pointer vers un exécutable personnalisé ou fixer un contexte de projet `.shrimplydb`, ajoutez ceci au fichier `settings.json` de Zed :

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
