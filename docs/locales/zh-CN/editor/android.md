# Android

## 系统要求

- **操作系统：** Android 13 或更高版本。
- **硬件：** 配备 Vulkan 1.1 且支持 Android Vulkan 硬件特性级别 1 的 64 位 ARM（`arm64-v8a`）设备。
- **包管理器：** [Obtainium](https://obtainium.imranr.dev)（跟踪 GitHub Releases 以实现自动更新）。

## 使用 Obtainium 安装

1. 在设备上安装 [Obtainium](https://obtainium.imranr.dev)。
2. 打开[将 Shrimply Tumbleweed 添加到 Obtainium](https://apps.obtainium.imranr.dev/redirect?r=obtainium://app/%7B%22id%22%3A%22dev.shrimply.app%22%2C%22url%22%3A%22https%3A%2F%2Fgithub.com%2Fsoirihiroka%2Fshrimply%22%2C%22author%22%3A%22soirihiroka%22%2C%22name%22%3A%22Shrimply%22%2C%22additionalSettings%22%3A%22%7B%5C%22includePrereleases%5C%22%3Afalse%2C%5C%22fallbackToOlderReleases%5C%22%3Atrue%2C%5C%22includeZips%5C%22%3Atrue%2C%5C%22apkFilterRegEx%5C%22%3A%5C%22shrimply-android-arm64%5C%22%2C%5C%22versionDetection%5C%22%3Afalse%2C%5C%22sortMethodChoice%5C%22%3A%5C%22date%5C%22%7D%22%7D)，点击**添加**以安装来自 `main` 分支的滚动构建。
3. 也可选择打开[将 Shrimply Dev 添加到 Obtainium](https://apps.obtainium.imranr.dev/redirect?r=obtainium://app/%7B%22id%22%3A%22dev.shrimply.app.dev%22%2C%22url%22%3A%22https%3A%2F%2Fgithub.com%2Fsoirihiroka%2Fshrimply%22%2C%22author%22%3A%22soirihiroka%22%2C%22name%22%3A%22Shrimply%20Dev%22%2C%22additionalSettings%22%3A%22%7B%5C%22includePrereleases%5C%22%3Atrue%2C%5C%22fallbackToOlderReleases%5C%22%3Atrue%2C%5C%22includeZips%5C%22%3Atrue%2C%5C%22apkFilterRegEx%5C%22%3A%5C%22shrimply-dev-android-arm64%5C%22%2C%5C%22versionDetection%5C%22%3Afalse%2C%5C%22sortMethodChoice%5C%22%3A%5C%22date%5C%22%7D%22%7D)，以并行安装来自 `dev` 分支的活跃开发构建（`dev.shrimply.app.dev`）。

### 手动安装 APK

或者，从 [GitHub Releases](https://github.com/soirihiroka/shrimply/releases) 下载 `shrimply-android-arm64.zip`（Tumbleweed）或 `shrimply-dev-android-arm64.zip`（Dev），解压其中的 `.apk` 并直接安装。

## 文件与存储

通过系统文档选择器打开媒体以导入副本。已保存的项目和导出的渲染文件会显示在 Android 的 **文件** 应用中。
