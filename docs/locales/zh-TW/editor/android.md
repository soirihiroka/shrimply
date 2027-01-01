# Android

## 系統需求

- **作業系統：** Android 13 或更新版本。
- **硬體：** 具備 Vulkan 1.1 與 Android Vulkan 硬體功能等級 1 的 64 位元 ARM（`arm64-v8a`）裝置。
- **套件管理員：** [Obtainium](https://obtainium.imranr.dev)（追蹤 GitHub Releases 以提供自動更新）。

## 使用 Obtainium 安裝

1. 在您的裝置上安裝 [Obtainium](https://obtainium.imranr.dev)。
2. 開啟 [將 Shrimply Tumbleweed 加入 Obtainium](https://apps.obtainium.imranr.dev/redirect?r=obtainium://app/%7B%22id%22%3A%22dev.shrimply.app%22%2C%22url%22%3A%22https%3A%2F%2Fgithub.com%2Fsoirihiroka%2Fshrimply%22%2C%22author%22%3A%22soirihiroka%22%2C%22name%22%3A%22Shrimply%22%2C%22additionalSettings%22%3A%22%7B%5C%22includePrereleases%5C%22%3Afalse%2C%5C%22fallbackToOlderReleases%5C%22%3Atrue%2C%5C%22includeZips%5C%22%3Atrue%2C%5C%22apkFilterRegEx%5C%22%3A%5C%22shrimply-android-arm64%5C%22%2C%5C%22versionDetection%5C%22%3Afalse%2C%5C%22sortMethodChoice%5C%22%3A%5C%22date%5C%22%7D%22%7D) 並點選 **新增**，以安裝來自 `main` 的滾動建置版本。
3. 您也可以選擇開啟 [將 Shrimply Dev 加入 Obtainium](https://apps.obtainium.imranr.dev/redirect?r=obtainium://app/%7B%22id%22%3A%22dev.shrimply.app.dev%22%2C%22url%22%3A%22https%3A%2F%2Fgithub.com%2Fsoirihiroka%2Fshrimply%22%2C%22author%22%3A%22soirihiroka%22%2C%22name%22%3A%22Shrimply%20Dev%22%2C%22additionalSettings%22%3A%22%7B%5C%22includePrereleases%5C%22%3Atrue%2C%5C%22fallbackToOlderReleases%5C%22%3Atrue%2C%5C%22includeZips%5C%22%3Atrue%2C%5C%22apkFilterRegEx%5C%22%3A%5C%22shrimply-dev-android-arm64%5C%22%2C%5C%22versionDetection%5C%22%3Afalse%2C%5C%22sortMethodChoice%5C%22%3A%5C%22date%5C%22%7D%22%7D)，以並存安裝來自 `dev` 的開發中建置版本（`dev.shrimply.app.dev`）。

### 手動安裝 APK

您也可以從 [GitHub Releases](https://github.com/soirihiroka/shrimply/releases) 下載 `shrimply-android-arm64.zip`（Tumbleweed）或 `shrimply-dev-android-arm64.zip`（Dev），解壓縮其中的 `.apk` 並直接安裝。

## 檔案與儲存空間

透過系統文件選擇器開啟媒體即可匯入複本。已儲存的專案與匯出的算繪結果會顯示在 Android 的 **檔案** 應用程式中。
