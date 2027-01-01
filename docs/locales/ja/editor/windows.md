# Windows

Windows ビルドはコミュニティによってサポートされています。

## 要件

- **OS:** Windows 10 以降（x86-64）。
- **GPU:** 最新の NVIDIA ドライバーを搭載した NVIDIA GPU（Turing から Blackwell まで。GTX 900 以降でも動作する場合があります）。
- **パッケージマネージャー:** [WinGet](https://aka.ms/getwinget)（Windows アプリ インストーラーに同梱）。

## WinGet でインストール

PowerShell でセットアップスクリプトを実行し、Shrimply WinGet ソースを登録して Shrimply Tumbleweed（`main` からのローリングビルド）をインストールします:

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Tumbleweed と並行して Shrimply Dev（`dev` からのアクティブ開発ビルド）をインストールするには（`shrimply-dev` が利用可能になります）:

```powershell
irm https://shrimply.pages.dev/install-dev.ps1 | iex
```

初回インストール時に同じ Windows アカウントで管理者プロンプトを承認し、新しいターミナルを開いて `shrimply`（または `shrimply-dev`）を使用してください。

最新ビルドにアップデートするには:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### ポータブルアーカイブ

または、[GitHub Releases](https://github.com/soirihiroka/shrimply/releases) から Windows 用 `.zip` アーカイブ（Tumbleweed は `shrimply-windows-x86_64.zip`、Dev は `shrimply-dev-windows-x86_64.zip`）をダウンロードして展開し、Tumbleweed の場合は `shrimply.exe`、Dev の場合は `shrimply-dev.exe` を実行してください。
