# Neovim

Integracja z Neovimem obsługuje pliki `.ebi` oraz starsze pliki `.sanim`. Wymaga
Neovima w wersji 0.11 lub nowszej oraz jego wbudowanego klienta LSP.

## Konfiguracja

Sklonuj repozytorium Shrimply i dodaj poniższy kod do `init.lua`, używając bezwzględnej
ścieżki do swojej kopii roboczej.

```lua
vim.opt.runtimepath:prepend('/path/to/shrimply/editor/crates/ebi/editors/neovim')
vim.lsp.enable('ebi')
```

Umieść te wiersze przed dowolnym jawnym poleceniem `filetype on` lub
`filetype plugin indent on` w `init.lua`.

Zainstaluj [Shrimply CLI](../../editor/cli.md) lub umieść samodzielne `ebi-lsp`
w `PATH`. Zobacz [Konfiguracja serwera językowego](language-server.md), aby poznać polecenie
budowania wersji samodzielnej i obsługę bieżących wartości projektu. Otwórz plik Ebi i uruchom
`:checkhealth vim.lsp`, aby sprawdzić, czy serwer został podłączony.

Aby nadpisać polecenie, dodaj poniższy kod przed `vim.lsp.enable('ebi')`.
Pomiń `--project` i jego ścieżkę, aby Shrimply wykrywało projekt z każdego
zapisanego pliku.

```lua
vim.lsp.config('ebi', {
  cmd = { '/path/to/shrimply', 'ebi', 'lsp', '--project', '/path/to/project.shrimplydb' },
})
```

Dla samodzielnego pliku wykonywalnego w niestandardowej lokalizacji użyj
`cmd = { '/path/to/ebi-lsp' }`.

## Edycja

Bufory Ebi używają komentarzy `#` i wcięć z czterech spacji. Serwer językowy
zapewnia podświetlanie semantyczne oraz diagnostykę. Naciśnij `K`, aby wyświetlić podgląd po najechaniu, lub
`Ctrl-X Ctrl-O` w trybie Insert, aby wywołać uzupełnianie. Użyj `:lua vim.lsp.buf.definition()`,
aby przejść do definicji, oraz `:lua vim.lsp.buf.format()`, aby sformatować bufor.
Aby wyświetlić wywnioskowane podpowiedzi typów dla bieżącego bufora, uruchom
`:lua vim.lsp.inlay_hint.enable(true, { bufnr = 0 })`.
