# Serveur de langage

Les intégrations VS Code, Zed et Neovim recherchent d’abord la
[CLI Shrimply](../../editor/cli.md) dans `PATH`, `~/.local/bin/shrimply` et
les emplacements standard des applications macOS avant de se rabattre sur le binaire autonome `ebi-lsp` dans
`PATH`.

## Valeurs du projet en direct au survol

Lorsque vous utilisez `shrimply ebi lsp`, le survol d’une entrée `reflect(...)` dans un fichier
`.ebi` enregistré affiche la valeur résolue pour chaque clip correspondant dans les sessions
de projet Shrimply actives. Les projets situés dans les répertoires parents sont détectés
automatiquement, ou vous pouvez passer explicitement `--project /path/to/project.shrimplydb`.
Enregistrez le tampon pour voir les valeurs en direct.

## Autres éditeurs LSP

Tout éditeur doté d’un client LSP stdio standard peut exécuter `shrimply ebi lsp` (ou
un binaire autonome `ebi-lsp` compilé avec `make -C editor/crates/ebi lsp-build`).
