# Windows

Windows ビルドはコミュニティによってサポートされています。

## 要件

- **OS:** Windows 10 以降（x86-64）。
- **GPU:** 最新の NVIDIA ドライバーを搭載した NVIDIA GPU（Turing から Blackwell まで。GTX 900 以降でも動作する場合があります）。
- **パッケージマネージャー:** [WinGet](https://aka.ms/getwinget)（Windows アプリ インストーラーに同梱）。

## WinGet でインストール

PowerShell でセットアップスクリプトを実行し、Shrimply の WinGet ソースを登録して Shrimply Dev をインストールします。

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

初回インストール時は同じ Windows アカウントで管理者権限の確認プロンプトを承認し、その後新しいターミナルを開いて `shrimply` を使用してください。

最新のビルドに更新するには、以下を実行します。

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
```

### ポータブルアーカイブ

別の方法として、[GitHub Releases](https://github.com/soirihiroka/shrimply/releases) から Windows 版の `.zip` アーカイブをダウンロードして展開し、`shrimply.exe` を実行することもできます。
