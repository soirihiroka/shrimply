# Language Server

Die Integrationen für VS Code, Zed und Neovim suchen nach der
[Shrimply-CLI](../../editor/cli.md) im `PATH`, unter `~/.local/bin/shrimply` sowie an
Standard-macOS-App-Speicherorten, bevor sie auf das eigenständige `ebi-lsp` im
`PATH` zurückgreifen.

## Live-Projektwerte beim Überfahren mit dem Mauszeiger

Bei Verwendung von `shrimply ebi lsp` zeigt das Überfahren einer `reflect(...)`-Eingabe in einer
gespeicherten `.ebi`-Datei den aufgelösten Wert für jeden passenden Clip in aktiven
Shrimply-Projektsitzungen. Projekte in übergeordneten Verzeichnissen werden automatisch
erkannt; alternativ kannst du `--project /path/to/project.shrimplydb` explizit übergeben.
Speichere den Puffer, um aktuelle Werte zu sehen.

## Andere LSP-Editoren

Jeder Editor mit einem standardmäßigen stdio-LSP-Client kann `shrimply ebi lsp` ausführen (oder
ein eigenständiges `ebi-lsp`, das mit `make -C editor/crates/ebi lsp-build` erstellt wurde).
