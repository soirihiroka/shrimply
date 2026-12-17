# Linux

## Requirements

- **OS:** x86-64 Linux (Fedora 44 or equivalent).
- **GPU:** Vulkan 1.3 driver, using NVDEC/NVENC on NVIDIA or VA-API on AMD (Mesa RADV/RadeonSI) and Intel.
- **Audio:** PipeWire or PulseAudio (ALSA alone is not supported).
- **Package manager:** [Flatpak](https://flatpak.org).

## Install with Flatpak

Install Shrimply Tumbleweed (rolling builds from `main`) for your user account:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-tumbleweed.flatpakref
```

To install Shrimply Dev (active development builds from `dev`) alongside Tumbleweed:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-dev.flatpakref
```

To update to the latest builds:

```console
$ flatpak update dev.shrimply.Shrimply dev.shrimply.Shrimply.Dev
```

### Manual bundle

Standalone `shrimply-x86_64.flatpak` (Tumbleweed) and `shrimply-dev-x86_64.flatpak` (Dev) bundles are also available on
[GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## GPU selection

Shrimply tries NVDEC, then VA-API, then software video decoding automatically.
To pick a specific Vulkan adapter, change **Settings → Performance →
Acceleration Device** and restart, or set
`SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Set `SHRIMPLY_GPU=nvdec` or
`SHRIMPLY_GPU=vaapi` to require hardware decoding.

For 3D ray-tracing denoising on Intel Xe and newer GPUs, install Intel's Level
Zero GPU driver for Open Image Denoise.
