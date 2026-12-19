# macOS

## 系統需求

- **作業系統：** macOS 15 或更新版本。
- **硬體：** Apple Silicon 或 Intel Mac。

## 在 Intel Mac 上安裝

從[發行頁面](https://github.com/soirihiroka/shrimply/releases)下載 `macos-x86_64.zip`，解壓縮後將 App 移至「應用程式」資料夾。

## 使用 Homebrew 安裝 (Apple Silicon)

安裝 Shrimply cask：

```console
$ brew install --cask soirihiroka/tap/shrimply
```

若要更新至最新建置版本：

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
```

## 平台說明

- Cask 會在安裝與升級時自動移除 macOS 隔離屬性（Shrimply 採用臨時簽章 ad-hoc signed）。
- Shrimply 在 macOS 上預設採用 Liquid Glass 視窗樣式；您可在 **設定 → 外觀** 中變更樣式。
