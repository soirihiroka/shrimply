# Linux

## Voraussetzungen

* x86_64-Linux (Fedora 44 oder gleichwertig).
* **GPU**: Vulkan-1.3-Treiber. Hardware-Videodekodierung/-enkodierung nutzt NVDEC/NVENC auf NVIDIA sowie VA-API auf AMD (Mesa RADV/RadeonSI) und Intel.
* **Audio**: **PipeWire** oder **PulseAudio** (ALSA allein wird nicht unterstützt).

## Installation

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-nori.flatpakref
```

Manuelle Flatpak-Pakete (`shrimply-nori-x86_64.flatpak`) sind ebenfalls unter [GitHub Releases](https://github.com/soirihiroka/shrimply/releases) verfügbar.

## GPU-Auswahl

Die automatische Auswahl versucht zuerst NVDEC, dann VA-API und schließlich Software-Videodekodierung. Um einen bestimmten Vulkan-Adapter auszuwählen, stelle **Einstellungen → Leistung → Beschleunigungsgerät** ein und starte neu, oder setze `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Um ein Hardware-Video-Backend zu erzwingen, setze `SHRIMPLY_GPU=nvdec` oder `SHRIMPLY_GPU=vaapi`.

Für 3D-Raytracing-Denoising auf Intel-Xe- und neueren GPUs installiere Intels Level-Zero-GPU-Treiber für Open Image Denoise.
