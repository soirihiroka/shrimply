# Linux

## Requirements

* x86_64 Linux (Fedora 44 or equivalent).
* **GPU**: a Vulkan 1.3 driver and an OpenGL driver that can present textures
  shared from Vulkan. On AMD Radeon, use Mesa RADV for Vulkan and RadeonSI for
  OpenGL and VA-API. On Intel, use the Vulkan, OpenGL, and VA-API drivers for your GPU.
  NVIDIA GPUs can use NVDEC for hardware video decoding.
* **Audio**: **PipeWire** or **PulseAudio** (ALSA alone is not supported).

## Install

You can install both editors side by side. For Nori, run

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-nori.flatpakref
```

For GTK, run

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-dev.flatpakref
```

The [release archives](https://github.com/soirihiroka/shrimply/releases)
also include `shrimply-nori-x86_64.flatpak` and `shrimply-gtk-x86_64.flatpak` for manual installation.

## GPU selection

Shrimply renders with Vulkan. Automatic selection tries NVDEC, then VA-API,
then software video decoding. To choose a specific Vulkan adapter, open
Settings → Performance → Acceleration Device and restart the editor, or set
`SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128` to the adapter's DRM render
node. To require a hardware video backend, set `SHRIMPLY_GPU=nvdec` or
`SHRIMPLY_GPU=vaapi`.

On AMD and Intel, Shrimply lists H.264 and H.265 VA-API export options when
the selected GPU and driver support those encoders. Shrimply tries to share
video surfaces directly with Vulkan. If the driver rejects the import, video
frames pass through system memory while VA-API still handles decoding or encoding.

For 3D ray-tracing denoising on Intel Xe and newer GPUs, install Intel's Level
Zero GPU driver to use Open Image Denoise; older Intel GPUs use the built-in
fallback.
