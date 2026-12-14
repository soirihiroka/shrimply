# Linux

## 系統需求

* x86_64 Linux（Fedora 44 或同等發行版）。
* **GPU**：Vulkan 1.3 驅動程式。硬體影片解碼／編碼在 NVIDIA 上使用 NVDEC/NVENC，在 AMD（Mesa RADV/RadeonSI）與 Intel 上則使用 VA-API。
* **音訊**：**PipeWire** 或 **PulseAudio**（不支援單獨使用 ALSA）。

## 安裝

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-nori.flatpakref
```

您也可以從 [GitHub Releases](https://github.com/soirihiroka/shrimply/releases) 取得手動安裝的 Flatpak 封裝檔（`shrimply-nori-x86_64.flatpak`）。

## GPU 選取

自動選取會依序嘗試 NVDEC、VA-API，最後才是軟體影片解碼。若要指定特定的 Vulkan 轉接器，請設定 **設定 → 效能 → 加速裝置** 並重新啟動，或設定 `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`。若要強制使用硬體影片後端，請設定 `SHRIMPLY_GPU=nvdec` 或 `SHRIMPLY_GPU=vaapi`。

若要在 Intel Xe 及更新的 GPU 上進行 3D 光線追蹤降噪，請安裝適用於 Open Image Denoise 的 Intel Level Zero GPU 驅動程式。
