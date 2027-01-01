# Neovim

Die Neovim-Integration unterstützt `.ebi`- und ältere `.sanim`-Dateien. Sie verwendet
Neovim 0.11 oder neuer sowie dessen integrierten LSP-Client.

## Einrichtung

Klone das Shrimply-Repository und füge dies zu deiner `init.lua` hinzu, wobei du den absoluten
Pfad zu deinem Checkout verwendest.

```lua
vim.opt.runtimepath:prepend('/path/to/shrimply/editor/crates/ebi/editors/neovim')
vim.lsp.enable('ebi')
```

Platziere diese Zeilen in der `init.lua` vor jedem expliziten `filetype on`- oder
`filetype plugin indent on`-Befehl.

Installiere die [Shrimply-CLI](../../editor/cli.md) oder lege das eigenständige `ebi-lsp`
in deinen `PATH`. Siehe [Einrichtung des Language Servers](language-server.md) für den
eigenständigen Build-Befehl und Live-Projektwerte. Öffne eine Ebi-Datei und führe
`:checkhealth vim.lsp` aus, um zu prüfen, ob der Server verbunden wurde.

Um den Befehl zu überschreiben, füge Folgendes vor `vim.lsp.enable('ebi')` hinzu.
Lasse `--project` und seinen Pfad weg, damit Shrimply das Projekt ausgehend von jeder
gespeicherten Datei automatisch erkennt.

```lua
vim.lsp.config('ebi', {
  cmd = { '/path/to/shrimply', 'ebi', 'lsp', '--project', '/path/to/project.shrimplydb' },
})
```

Für eine eigenständige ausführbare Datei an einem benutzerdefinierten Ort verwende
`cmd = { '/path/to/ebi-lsp' }`.

## Bearbeiten

Ebi-Puffer verwenden `#`-Kommentare und eine Einrückung von vier Leerzeichen. Der Language Server
bietet semantische Hervorhebung und Diagnosen. Drücke `K` für Hover-Informationen oder
`Ctrl-X Ctrl-O` im Einfügemodus für Vervollständigungen. Verwende `:lua vim.lsp.buf.definition()`,
um zu einer Definition zu springen, und `:lua vim.lsp.buf.format()`, um den Puffer zu formatieren.
Um abgeleitete Typ-Hinweise für den aktuellen Puffer anzuzeigen, führe
`:lua vim.lsp.inlay_hint.enable(true, { bufnr = 0 })` aus.
