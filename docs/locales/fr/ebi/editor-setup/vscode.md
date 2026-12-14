# VS Code

L’extension VS Code (`editor/crates/ebi/editors/vscode`) fournit la coloration syntaxique TextMate
pour les fichiers `.ebi` et se connecte à `shrimply ebi lsp`.

* Double-cliquez sur une indication de type inféré pour insérer son annotation explicite `: Type`.
* Définissez `ebi.server.path` pour remplacer le chemin de l’exécutable, ou
  `ebi.server.arguments` (par exemple
  `["ebi", "lsp", "--project", "/path/to/project.shrimp"]`) pour fixer un contexte de projet.
  Rechargez la fenêtre VS Code après avoir modifié les paramètres du serveur.
* L’extension est désactivée dans les espaces de travail non approuvés.

Pour compiler et installer le paquet VSIX localement :

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```
