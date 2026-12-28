# Neovim

L'integrazione per Neovim supporta i file `.ebi` e i file legacy `.sanim`.
Richiede Neovim 0.11 o versione successiva e il suo client LSP integrato.

## Configurazione

Clona il repository di Shrimply e aggiungi queste righe a `init.lua`, utilizzando
il percorso assoluto della tua copia locale.

```lua
vim.opt.runtimepath:prepend('/path/to/shrimply/editor/crates/ebi/editors/neovim')
vim.lsp.enable('ebi')
```

Inserisci queste righe prima di qualsiasi comando esplicito `filetype on` o
`filetype plugin indent on` in `init.lua`.

Installa la [CLI di Shrimply](../../editor/cli.md) oppure rendi disponibile
l'eseguibile autonomo `ebi-lsp` in `PATH`. Consulta
[Configurazione del language server](language-server.md) per il comando di
compilazione autonomo e i valori del progetto in tempo reale. Apri un file Ebi
ed esegui `:checkhealth vim.lsp` per verificare se il server si è collegato.

Per sovrascrivere il comando, aggiungi quanto segue prima di
`vim.lsp.enable('ebi')`. Ometti `--project` e il relativo percorso per consentire
a Shrimply di rilevare automaticamente il progetto da ciascun file salvato.

```lua
vim.lsp.config('ebi', {
  cmd = { '/path/to/shrimply', 'ebi', 'lsp', '--project', '/path/to/project.shrimplydb' },
})
```

Per un eseguibile autonomo in un percorso personalizzato, usa
`cmd = { '/path/to/ebi-lsp' }`.

## Modifica

I buffer Ebi usano commenti con `#` e indentazione a quattro spazi. Il language
server fornisce evidenziazione semantica e diagnostica. Premi `K` per le
informazioni al passaggio del cursore oppure `Ctrl-X Ctrl-O` in modalità
Inserimento per il completamento. Usa `:lua vim.lsp.buf.definition()` per
passare a una definizione e `:lua vim.lsp.buf.format()` per formattare il
buffer. Per mostrare i suggerimenti sui tipi inferiti nel buffer corrente,
esegui `:lua vim.lsp.inlay_hint.enable(true, { bufnr = 0 })`.
