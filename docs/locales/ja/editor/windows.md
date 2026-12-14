# Windows

Windows は現在、コミュニティによってサポートされています。

## 要件

* **OS**: Windows 10 以降（x86_64）。
* **GPU**: 最新の NVIDIA ドライバーを搭載した互換性のある NVIDIA GPU（Turing から Blackwell まで。GTX 900 以降でも動作する場合があります）。

## インストール

### WinGet

[WinGet](https://aka.ms/getwinget) をインストールした状態で、PowerShell で以下を実行します。

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

初回使用時は、同じ Windows アカウントで管理者権限の確認プロンプトを承認してください。[セットアップスクリプト](https://shrimply.pages.dev/install.ps1)はカタログ証明書の SHA-256 を検証したうえで、このコンピューターで信頼して Shrimply ソースを登録します。その後、WinGet がアカウント向けに Shrimply Dev をインストールします。`shrimply` を実行するには、新しいターミナルを開いてください。

Shrimply Dev を更新するには、以下を実行します。

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### ポータブル ZIP

[GitHub Releases](https://github.com/soirihiroka/shrimply/releases) から Windows 版 ZIP をダウンロードして展開し、`shrimply.exe` を実行します。
