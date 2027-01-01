# Android

## 要件

- **OS:** Android 13 以降。
- **ハードウェア:** Vulkan 1.1 および Android Vulkan ハードウェア機能レベル 1 に対応した 64 ビット ARM（`arm64-v8a`）デバイス。
- **パッケージマネージャー:** [Obtainium](https://obtainium.imranr.dev)（自動アップデートのために GitHub Releases を追跡します）。

## Obtainium でインストール

1. デバイスに [Obtainium](https://obtainium.imranr.dev) をインストールします。
2. [Obtainium に Shrimply Tumbleweed を追加](https://apps.obtainium.imranr.dev/redirect?r=obtainium://app/%7B%22id%22%3A%22dev.shrimply.app%22%2C%22url%22%3A%22https%3A%2F%2Fgithub.com%2Fsoirihiroka%2Fshrimply%22%2C%22author%22%3A%22soirihiroka%22%2C%22name%22%3A%22Shrimply%22%2C%22additionalSettings%22%3A%22%7B%5C%22includePrereleases%5C%22%3Afalse%2C%5C%22fallbackToOlderReleases%5C%22%3Atrue%2C%5C%22includeZips%5C%22%3Atrue%2C%5C%22apkFilterRegEx%5C%22%3A%5C%22shrimply-android-arm64%5C%22%2C%5C%22versionDetection%5C%22%3Afalse%2C%5C%22sortMethodChoice%5C%22%3A%5C%22date%5C%22%7D%22%7D) を開き、**追加** をタップして `main` からのローリングビルドをインストールします。
3. 必要に応じて [Obtainium に Shrimply Dev を追加](https://apps.obtainium.imranr.dev/redirect?r=obtainium://app/%7B%22id%22%3A%22dev.shrimply.app.dev%22%2C%22url%22%3A%22https%3A%2F%2Fgithub.com%2Fsoirihiroka%2Fshrimply%22%2C%22author%22%3A%22soirihiroka%22%2C%22name%22%3A%22Shrimply%20Dev%22%2C%22additionalSettings%22%3A%22%7B%5C%22includePrereleases%5C%22%3Atrue%2C%5C%22fallbackToOlderReleases%5C%22%3Atrue%2C%5C%22includeZips%5C%22%3Atrue%2C%5C%22apkFilterRegEx%5C%22%3A%5C%22shrimply-dev-android-arm64%5C%22%2C%5C%22versionDetection%5C%22%3Afalse%2C%5C%22sortMethodChoice%5C%22%3A%5C%22date%5C%22%7D%22%7D) を開き、`dev` からのアクティブ開発ビルドを並行してインストールします（`dev.shrimply.app.dev`）。

### 手動 APK

または、[GitHub Releases](https://github.com/soirihiroka/shrimply/releases) から `shrimply-android-arm64.zip`（Tumbleweed）または `shrimply-dev-android-arm64.zip`（Dev）をダウンロードし、中の `.apk` を展開して直接インストールしてください。

## ファイルとストレージ

コピーを読み込むには、システムのドキュメントピッカーからメディアを開いてください。保存されたプロジェクトと書き出したレンダリング結果は、Android の **Files** アプリに表示されます。
