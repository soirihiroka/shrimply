# GitHub Copilot

在剪輯片段檢查器的 **原始碼** 分頁中編輯[屬性運算式](../../ebi/expressions.md)與 `.ebi` 檔案時，Shrimply 可以顯示 GitHub Copilot 的行內建議。選擇 **預覽** 可觀看動畫，選擇 **原始碼** 則可返回程式碼。

## 設定

1. 開啟 **設定 → 整合 → GitHub Copilot**。
2. 如果看到 **安裝**，請選擇它以從 npm 下載獨立版的 [GitHub Copilot 語言伺服器](https://github.com/github/copilot-language-server-release#readme)。Shrimply 會驗證下載內容並將其安裝至您的使用者帳戶。如果 Shrimply 已經在您的 `PATH` 中找到 `copilot-language-server`，則可略過此步驟。
3. 選擇 **登入**，並在開啟的 GitHub 頁面中輸入 Shrimply 所顯示的裝置代碼。

安裝程式支援 x64 與 ARM64 架構的 Linux、macOS 及 Windows。
無需安裝 Node.js、npm 或 Bun 即可執行。

Shrimply 會在之後啟動時自動還原已儲存的登入狀態。

## 行內建議

使用 **GitHub Copilot** 下方的 **行內建議** 切換開關，即可在維持登入狀態下開啟或關閉建議功能。啟用後，Shrimply 會將目前編輯的運算式與相關的 Ebi 參考文字，或是目前開啟的 Ebi 檔案原始碼，分享給 GitHub Copilot。

建議會顯示在行尾：

- <kbd>Tab</kbd>：接受建議
- <kbd>Esc</kbd>：忽略建議
- <kbd>Ctrl+Shift+Space</kbd>：手動請求建議
