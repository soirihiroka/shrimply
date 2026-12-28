# Linux

## 系统要求

- **操作系统：** x86-64 Linux（Fedora 44 或同等发行版）。
- **GPU：** Vulkan 1.3 驱动，在 NVIDIA 上使用 NVDEC/NVENC，或在 AMD（Mesa RADV/RadeonSI）和 Intel 上使用 VA-API。
- **音频：** PipeWire 或 PulseAudio（不支持仅使用 ALSA）。
- **包管理器：** [Flatpak](https://flatpak.org)。

## 使用 Flatpak 安装

为当前用户账户安装 Shrimply Tumbleweed（来自 `main` 分支的滚动构建）：

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-tumbleweed.flatpakref
```

如需与 Tumbleweed 并行安装 Shrimply Dev（来自 `dev` 分支的活跃开发构建）：

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-dev.flatpakref
```

更新到最新构建：

```console
$ flatpak update dev.shrimply.Shrimply dev.shrimply.Shrimply.Dev
```

### 手动安装包

独立的 `shrimply-x86_64.flatpak`（Tumbleweed）和 `shrimply-dev-x86_64.flatpak`（Dev）安装包也可在 [GitHub Releases](https://github.com/soirihiroka/shrimply/releases) 下载。

## GPU 选择

Shrimply 会自动依次尝试 NVDEC、VA-API，然后回退到软件视频解码。如需指定特定的 Vulkan 适配器，请更改 **设置 → 性能 → 加速设备** 并重启，或设置 `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`。如需强制使用硬件解码，请设置 `SHRIMPLY_GPU=nvdec` 或 `SHRIMPLY_GPU=vaapi`。

如需在 Intel Xe 及更新的 GPU 上进行 3D 光线追踪降噪，请安装适用于 Open Image Denoise 的 Intel Level Zero GPU 驱动。
