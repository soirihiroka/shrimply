# Neovim

Neovim 整合套件支援 `.ebi` 與舊版 `.sanim` 檔案，需使用 Neovim 0.11 或更新版本及其內建 LSP 用戶端。

## 設定

複製 Shrimply 儲存庫並將下列內容加入 `init.lua`，同時將路徑替換為您本機複製位置的絕對路徑。

```lua
vim.opt.runtimepath:prepend('/path/to/shrimply/editor/crates/ebi/editors/neovim')
vim.lsp.enable('ebi')
```

請將這些設定放在 `init.lua` 中任何明確的 `filetype on` 或 `filetype plugin indent on` 指令之前。

請安裝 [Shrimply CLI](../../editor/cli.md)，或將獨立版 `ebi-lsp` 放入 `PATH` 中。有關獨立版建置指令與即時專案數值，請參閱[語言伺服器設定](language-server.md)。開啟任一 Ebi 檔案並執行 `:checkhealth vim.lsp`，即可確認伺服器是否已成功掛載。

若要覆寫執行指令，請在 `vim.lsp.enable('ebi')` 之前加入以下內容。省略 `--project` 及其路徑可讓 Shrimply 從每個已儲存的檔案自動探索專案。

```lua
vim.lsp.config('ebi', {
  cmd = { '/path/to/shrimply', 'ebi', 'lsp', '--project', '/path/to/project.shrimplydb' },
})
```

若要使用位於自訂路徑的獨立執行檔，請設定 `cmd = { '/path/to/ebi-lsp' }`。

## 編輯

Ebi 緩衝區使用 `#` 註解與四個空白鍵縮排。語言伺服器會提供語意突顯與診斷訊息。在一般模式下按 `K` 可檢視懸停資訊，在插入模式下按 `Ctrl-X Ctrl-O` 可觸發自動完成。使用 `:lua vim.lsp.buf.definition()` 可跳至定義位置，使用 `:lua vim.lsp.buf.format()` 可格式化緩衝區。若要為目前緩衝區顯示推斷型別提示，請執行 `:lua vim.lsp.inlay_hint.enable(true, { bufnr = 0 })`。
