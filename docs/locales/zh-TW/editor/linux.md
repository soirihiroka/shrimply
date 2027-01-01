# Linux

## 系統需求

- **作業系統：** x86-64 Linux（Fedora 44 或同等發行版）。
- **GPU：** Vulkan 1.3 驅動程式，在 NVIDIA 上使用 NVDEC/NVENC，或在 AMD（Mesa RADV/RadeonSI）與 Intel 上使用 VA-API。
- **音訊：** PipeWire 或 PulseAudio（不支援單獨使用 ALSA）。
- **套件管理員：** [Flatpak](https://flatpak.org)。

## 使用 Flatpak 安裝

為您的使用者帳號安裝 Shrimply Tumbleweed（來自 `main` 的滾動建置版本）：

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-tumbleweed.flatpakref
```

若要與 Tumbleweed 並存安裝 Shrimply Dev（來自 `dev` 的開發中建置版本）：

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-dev.flatpakref
```

若要更新至最新建置版本：

```console
$ flatpak update dev.shrimply.Shrimply dev.shrimply.Shrimply.Dev
```

### 手動封裝檔

[GitHub Releases](https://github.com/soirihiroka/shrimply/releases) 也提供獨立的 `shrimply-x86_64.flatpak`（Tumbleweed）與 `shrimply-dev-x86_64.flatpak`（Dev）套件檔。

## GPU 選取

Shrimply 會自動依序嘗試 NVDEC、VA-API，最後才是軟體影片解碼。若要指定特定的 Vulkan 轉接器，請變更 **設定 → 效能 → 加速裝置** 並重新啟動，或設定 `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`。設定 `SHRIMPLY_GPU=nvdec` 或 `SHRIMPLY_GPU=vaapi` 可強制使用硬體解碼。

若要在 Intel Xe 及更新的 GPU 上進行 3D 光線追蹤降噪，請安裝適用於 Open Image Denoise 的 Intel Level Zero GPU 驅動程式。
