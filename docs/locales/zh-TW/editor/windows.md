# Windows

Windows 目前由社群提供支援。

## 系統需求

* **作業系統**：Windows 10 或更新版本（x86_64）。
* **GPU**：相容的 NVIDIA GPU（Turing 至 Blackwell 架構；GTX 900+ 亦可能支援），並安裝最新的 NVIDIA 驅動程式。

## 安裝

### WinGet

在已安裝 [WinGet](https://aka.ms/getwinget) 的環境下於 PowerShell 執行以下指令。

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

首次使用時，請以同一個 Windows 帳戶核准系統管理員提示。[安裝指令碼](https://shrimply.pages.dev/install.ps1)會在信任此電腦上的目錄憑證並註冊 Shrimply 來源之前，先檢查其 SHA-256 雜湊值。接著 WinGet 會為您的帳戶安裝 Shrimply Dev。請開啟新的終端機來執行 `shrimply`。

若要更新 Shrimply Dev，請執行

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### 免安裝 ZIP

從 [GitHub Releases](https://github.com/soirihiroka/shrimply/releases) 下載 Windows ZIP 壓縮檔，解壓縮後執行 `shrimply.exe`。
