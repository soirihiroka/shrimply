# Linux

## Requirements

* **OS & display**: x86_64 Linux (Fedora 44 or equivalent) running **Wayland**.
* **GPU**: a Vulkan 1.3 driver and an OpenGL driver that can share textures
  with it. FFmpeg can use NVIDIA NVDEC or VA-API for hardware video decoding.
* **Audio**: **PipeWire** or **PulseAudio** (ALSA alone is not supported).

## Install

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-dev.flatpakref
```

The [release archives](https://github.com/soirihiroka/shrimply/releases)
also include `shrimply-gtk-x86_64.flatpak` for manual installation.

## GPU selection

Shrimply renders with Vulkan. Automatic selection tries NVDEC, then VA-API,
then software video decoding. To choose a specific Vulkan adapter, open
Settings → Performance → Acceleration Device and restart the editor, or set
`SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128` to the adapter's DRM render
node. To require a hardware video backend, set `SHRIMPLY_GPU=nvdec` or
`SHRIMPLY_GPU=vaapi`.

For 3D ray-tracing denoising on Intel Xe and newer GPUs, install Intel's Level
Zero GPU driver to use Open Image Denoise; older Intel GPUs use the built-in
fallback.
