# Linux

## 系统要求

* x86_64 Linux（Fedora 44 或同等发行版）。
* **GPU**：Vulkan 1.3 驱动。硬件视频编解码在 NVIDIA 上使用 NVDEC/NVENC，在 AMD（Mesa RADV/RadeonSI）和 Intel 上使用 VA-API。
* **音频**：**PipeWire** 或 **PulseAudio**（不支持仅使用 ALSA）。

## 安装

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-nori.flatpakref
```

[GitHub Releases](https://github.com/soirihiroka/shrimply/releases) 也提供手动安装的 Flatpak 包（`shrimply-nori-x86_64.flatpak`）。

## GPU 选择

自动选择会依次尝试 NVDEC、VA-API，然后回退到软件视频解码。如需指定特定的 Vulkan 适配器，请设置 **设置 → 性能 → 加速设备** 并重启，或设置 `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`。如需强制使用硬件视频后端，请设置 `SHRIMPLY_GPU=nvdec` 或 `SHRIMPLY_GPU=vaapi`。

如需在 Intel Xe 及更新的 GPU 上进行 3D 光线追踪降噪，请安装适用于 Open Image Denoise 的 Intel Level Zero GPU 驱动。
