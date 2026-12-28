# macOS

## 系统要求

- **操作系统：**macOS 15 或更高版本。
- **硬件：**支持 Metal 和 VideoToolbox 的 Apple Silicon 或 Intel Mac。

## 在 Intel Mac 上安装

从 [Releases](https://github.com/soirihiroka/shrimply/releases) 下载对应通道的 `macos-x86_64.zip` 压缩包，解压并将应用移至“应用程序”文件夹。这些构建使用临时签名（ad-hoc signing）。可选的 RED 和 Blackmagic RAW 下载仅适用于 macOS 上的 Apple Silicon 设备。

## 使用 Homebrew 安装 (Apple Silicon)

安装 Shrimply Tumbleweed（来自 `main` 分支的滚动构建）：

```console
$ brew install --cask soirihiroka/tap/shrimply
```

如需与 Tumbleweed 并行安装 Shrimply Dev（来自 `dev` 分支的活跃开发构建，应用名为 `Shrimply Dev.app`）：

```console
$ brew install --cask soirihiroka/tap/shrimply-dev
```

更新到最新构建：

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
$ brew upgrade --cask soirihiroka/tap/shrimply-dev
```

## 平台说明

- 两个 cask 在安装和升级时都会自动移除 macOS 隔离属性（Shrimply 使用临时签名）。
- Shrimply 在 macOS 上默认使用 Liquid Glass 窗口样式；可在**设置 → 外观**中更改样式。
