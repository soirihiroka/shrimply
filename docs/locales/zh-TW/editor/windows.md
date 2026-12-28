# Windows

Windows 建置版本由社群提供支援。

## 系統需求

- **作業系統：** Windows 10 或更新版本（x86-64）。
- **GPU：** NVIDIA GPU（Turing 至 Blackwell 架構；GTX 900+ 亦可能支援），並安裝最新的 NVIDIA 驅動程式。
- **套件管理員：** [WinGet](https://aka.ms/getwinget)（隨 Windows 應用程式安裝程式提供）。

## 使用 WinGet 安裝

在 PowerShell 中執行安裝指令碼，以註冊 Shrimply WinGet 來源並安裝 Shrimply Tumbleweed（來自 `main` 的滾動建置版本）：

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

若要與 Tumbleweed 並存安裝 Shrimply Dev（來自 `dev` 的開發中建置版本，會提供 `shrimply-dev` 指令）：

```powershell
irm https://shrimply.pages.dev/install-dev.ps1 | iex
```

首次安裝時請使用同一個 Windows 帳號核准系統管理員提示，然後開啟新的終端機即可使用 `shrimply`（或 `shrimply-dev`）。

若要更新至最新建置版本：

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### 免安裝封存檔

您也可以從 [GitHub Releases](https://github.com/soirihiroka/shrimply/releases) 下載 Windows `.zip` 壓縮檔（Tumbleweed 為 `shrimply-windows-x86_64.zip`，Dev 為 `shrimply-dev-windows-x86_64.zip`），解壓縮後執行 `shrimply.exe`（Tumbleweed）或 `shrimply-dev.exe`（Dev）。
