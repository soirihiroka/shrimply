# 語言伺服器

VS Code、Zed 與 Neovim 整合套件會依序檢查 `PATH`、`~/.local/bin/shrimply` 以及標準 macOS 應用程式路徑中是否有 [Shrimply CLI](../../editor/cli.md)，若未找到才會改用 `PATH` 上的獨立版 `ebi-lsp`。

## 游標懸停時顯示即時專案數值

使用 `shrimply ebi lsp` 時，在已儲存的 `.ebi` 檔案中將游標懸停於 `reflect(...)` 輸入上，會顯示使用中 Shrimply 專案工作階段裡每個相符剪輯片段的解析後數值。系統會自動探索上層目錄中的專案，您也可以明確傳入 `--project /path/to/project.shrimplydb`。請先儲存緩衝區以檢視即時數值。

## 其他支援 LSP 的編輯器

任何具備標準 stdio LSP 用戶端的編輯器皆可執行 `shrimply ebi lsp`（或透過 `make -C editor/crates/ebi lsp-build` 建置的獨立版 `ebi-lsp`）。
