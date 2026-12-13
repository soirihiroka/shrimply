# Linux

## Requirements

* x86_64 Linux (Fedora 44 or equivalent).
* **GPU**: Vulkan 1.3 driver. Hardware video decode/encode uses NVDEC/NVENC on NVIDIA and VA-API on AMD (Mesa RADV/RadeonSI) and Intel.
* **Audio**: **PipeWire** or **PulseAudio** (ALSA alone is not supported).

## Install

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-nori.flatpakref
```

Manual Flatpak bundles (`shrimply-nori-x86_64.flatpak`) are also available on [GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## GPU selection

Automatic selection tries NVDEC, then VA-API, then software video decoding. To choose a specific Vulkan adapter, set **Settings → Performance → Acceleration Device** and restart, or set `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. To require a hardware video backend, set `SHRIMPLY_GPU=nvdec` or `SHRIMPLY_GPU=vaapi`.

For 3D ray-tracing denoising on Intel Xe and newer GPUs, install Intel's Level Zero GPU driver for Open Image Denoise.
