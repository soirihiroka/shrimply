# macOS

## 系統需求

- **作業系統：** macOS 15 或以上版本。
- **硬體：** 支援 Metal 與 VideoToolbox 的 Apple Silicon 或 Intel Mac。

## 在 Intel Mac 上安裝

從 [Releases](https://github.com/soirihiroka/shrimply/releases) 下載對應頻道版本的 `macos-x86_64.zip` 壓縮檔，解壓縮後將應用程式移至「應用程式」資料夾。這些建置版本使用 ad-hoc 簽章。選用的 RED 與 Blackmagic RAW 下載項目僅適用於 macOS 上的 Apple Silicon。

## 使用 Homebrew 安裝 (Apple Silicon)

安裝 Shrimply Tumbleweed（來自 `main` 的滾動建置版本）：

```console
$ brew install --cask soirihiroka/tap/shrimply
```

若要將 Shrimply Dev（來自 `dev` 的開發中建置版本）以 `Shrimply Dev.app` 與 Tumbleweed 並存安裝：

```console
$ brew install --cask soirihiroka/tap/shrimply-dev
```

若要更新至最新建置版本：

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
$ brew upgrade --cask soirihiroka/tap/shrimply-dev
```

## 平台說明

- 這兩個 cask 在安裝與升級時都會自動移除 macOS 隔離屬性（Shrimply 採用 ad-hoc 簽章）。
- Shrimply 在 macOS 上預設使用 Liquid Glass 視窗樣式；您可以在 **設定 → 外觀** 中變更樣式。
