# macOS

## 系统要求

- **操作系统：** macOS 15 或更高版本。
- **硬件：** Apple Silicon Mac。
- **包管理器：** [Homebrew](https://brew.sh)。

## 使用 Homebrew 安装

安装 Shrimply cask：

```console
$ brew install --cask soirihiroka/tap/shrimply
```

如需更新到最新构建：

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
```

## 平台说明

- 该 cask 会在安装和升级时自动移除 macOS 隔离属性（Shrimply 采用临时签名 ad-hoc signed）。
- Shrimply 在 macOS 上默认采用 Liquid Glass 窗口样式；可在 **设置 → 外观** 中更改样式。
