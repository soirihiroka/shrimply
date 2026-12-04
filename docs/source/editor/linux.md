# Linux

## Requirements

* **OS & display**: x86_64 Linux (Fedora 44 or equivalent) running **Wayland**.
* **GPU**: a compatible NVIDIA GPU (Turing through Blackwell; GTX 900+ may
  work) with NVIDIA drivers, **or** an Intel GPU with Mesa's Intel
  Vulkan/OpenGL drivers and Intel's VA-API media driver.
* **Audio**: **PipeWire** or **PulseAudio** (ALSA alone is not supported).

## Install

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-dev.flatpakref
```

The [release archives](https://github.com/soirihiroka/shrimply/releases)
also include `shrimply-gtk-x86_64.flatpak` for manual installation.

## GPU selection

Shrimply uses NVIDIA automatically when available, and Intel otherwise. To
choose a specific GPU, open
Settings → Performance → Acceleration Device and restart
the editor, or set `SHRIMPLY_GPU=intel` / `SHRIMPLY_GPU=cuda` (and
`SHRIMPLY_INTEL_DEVICE=/dev/dri/renderD128` if you have multiple Intel
devices).

For 3D ray-tracing denoising on Intel Xe and newer GPUs, install Intel's Level
Zero GPU driver to use Open Image Denoise; older Intel GPUs use the built-in
fallback.
