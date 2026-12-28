# Language Server

Le integrazioni per VS Code, Zed e Neovim cercano la
[CLI di Shrimply](../../editor/cli.md) in `PATH`, in `~/.local/bin/shrimply` e nei
percorsi standard delle applicazioni macOS prima di ripiegare sull'eseguibile
autonomo `ebi-lsp` in `PATH`.

## Valori del progetto in tempo reale al passaggio del mouse

Quando si utilizza `shrimply ebi lsp`, passando il mouse su un input
`reflect(...)` in un file `.ebi` salvato viene mostrato il valore risolto per
ciascuna clip corrispondente nelle sessioni di progetto Shrimply attive. I
progetti nelle directory superiori vengono rilevati automaticamente, oppure è
possibile passare esplicitamente `--project /path/to/project.shrimplydb`. Salva il
buffer per vedere i valori aggiornati in tempo reale.

## Altri editor LSP

Qualsiasi editor dotato di un client LSP stdio standard può eseguire
`shrimply ebi lsp` (oppure un eseguibile autonomo `ebi-lsp` compilato con
`make -C editor/crates/ebi lsp-build`).
