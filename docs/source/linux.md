# Linux

## Requirements

* **OS & display**: x86_64 Linux (Fedora 44 or equivalent) running **Wayland**.
* **GPU**: a compatible NVIDIA GPU (Turing through Blackwell; GTX 900+ may
  work) with NVIDIA drivers, **or** an Intel GPU with Mesa's Intel
  Vulkan/OpenGL drivers and Intel's VA-API media driver.
* **Audio**: **PipeWire** or **PulseAudio** (ALSA alone is not supported).

## Install and launch

Shrimply provides pre-alpha GTK builds via Flatpak. Add the Shrimply Dev
repository and install the app:

```console
$ flatpak remote-add --user --if-not-exists shrimply-prerelease https://soirihiroka.github.io/shrimply/shrimply-dev.flatpakrepo
$ flatpak install --user shrimply-prerelease dev.shrimply.Shrimply
$ flatpak run dev.shrimply.Shrimply
```

## Update

The Shrimply Dev repository receives builds from the `main` branch:

```console
$ flatpak update --user dev.shrimply.Shrimply
```

## Install a downloaded bundle

Alternatively, download `shrimply-gtk-x86_64.flatpak` from the [GitHub releases page](https://github.com/soirihiroka/shrimply/releases) and run from the download
directory:

```console
$ flatpak install --user ./shrimply-gtk-x86_64.flatpak
```

The bundle also receives updates from the Shrimply Dev repository.

## GPU selection

Shrimply uses NVIDIA automatically when available, and Intel otherwise. To
choose a specific GPU, open
Preferences → Performance → Acceleration device and restart
the editor, or set `SHRIMPLY_GPU=intel` / `SHRIMPLY_GPU=cuda` (and
`SHRIMPLY_INTEL_DEVICE=/dev/dri/renderD128` if you have multiple Intel
devices).

For 3D ray-tracing denoising on Intel Xe and newer GPUs, install Intel's Level
Zero GPU driver to use Open Image Denoise; older Intel GPUs use the built-in
fallback.

## Terminal command

To use the `shrimply` CLI from your host terminal, open
Preferences → External and select <span class="guilabel">Install</span> next
to <span class="guilabel">CLI</span>. See [Agent Editing CLI](integrations/cli.md) for details.

To build Shrimply from source (or via Nix), see [Development](development.md).
