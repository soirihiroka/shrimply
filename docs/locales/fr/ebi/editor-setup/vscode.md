# VS Code

L’extension VS Code (`editor/crates/ebi/editors/vscode`) fournit la coloration syntaxique pour les fichiers `.ebi` et se connecte à `shrimply ebi lsp`. L’extension est désactivée dans les espaces de travail non approuvés.

## Installation

Compilez et installez le paquet VSIX localement :

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```

Installez la [CLI de Shrimply](../../editor/cli.md) ou placez l’exécutable autonome `ebi-lsp` dans `PATH` ; voir [Serveur de langage](language-server.md).

## Configuration et édition

- Double-cliquez sur une indication de type inféré pour insérer son annotation explicite `: Type`.
- Définissez `ebi.server.path` pour remplacer le chemin de l’exécutable, ou `ebi.server.arguments` (tel que `["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]`) pour fixer un contexte de projet, puis rechargez la fenêtre VS Code.
