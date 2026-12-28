# Serwer językowy

Integracje dla VS Code, Zed i Neovim szukają narzędzia
[Shrimply CLI](../../editor/cli.md) w `PATH`, `~/.local/bin/shrimply` oraz
standardowych lokalizacjach aplikacji w systemie macOS, zanim przejdą awaryjnie do samodzielnego `ebi-lsp` w
`PATH`.

## Podgląd bieżących wartości projektu po najechaniu

Podczas korzystania z `shrimply ebi lsp` najechanie kursorem na wejście `reflect(...)` w zapisanym
pliku `.ebi` wyświetla obliczoną wartość dla każdego pasującego klipu w aktywnych
sesjach projektów Shrimply. Projekty w katalogach nadrzędnych są wykrywane
automatycznie; możesz też jawnie przekazać `--project /path/to/project.shrimplydb`.
Zapisz bufor, aby zobaczyć bieżące wartości.

## Inne edytory LSP

Dowolny edytor ze standardowym klientem LSP przez stdio może uruchamiać `shrimply ebi lsp` (lub
samodzielne `ebi-lsp` zbudowane za pomocą `make -C editor/crates/ebi lsp-build`).
