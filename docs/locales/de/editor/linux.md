# Linux

## Voraussetzungen

- **Betriebssystem:** x86-64-Linux (Fedora 44 oder gleichwertig).
- **GPU:** Vulkan-1.3-Treiber mit NVDEC/NVENC auf NVIDIA oder VA-API auf AMD (Mesa RADV/RadeonSI) und Intel.
- **Audio:** PipeWire oder PulseAudio (ALSA allein wird nicht unterstützt).
- **Paketmanager:** [Flatpak](https://flatpak.org).

## Mit Flatpak installieren

Installiere Shrimply Tumbleweed (fortlaufende Builds aus `main`) für dein Benutzerkonto:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-tumbleweed.flatpakref
```

Um Shrimply Dev (aktive Entwicklungs-Builds aus `dev`) parallel zu Tumbleweed zu installieren:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-dev.flatpakref
```

Um auf die neuesten Builds zu aktualisieren:

```console
$ flatpak update dev.shrimply.Shrimply dev.shrimply.Shrimply.Dev
```

### Manuelles Paket

Eigenständige `shrimply-x86_64.flatpak`- (Tumbleweed) und `shrimply-dev-x86_64.flatpak`-Pakete (Dev) sind ebenfalls auf [GitHub Releases](https://github.com/soirihiroka/shrimply/releases) verfügbar.

## GPU-Auswahl

Shrimply versucht automatisch zuerst NVDEC, dann VA-API und schließlich
Software-Videodekodierung. Um einen bestimmten Vulkan-Adapter auszuwählen,
ändere **Einstellungen → Leistung → Beschleunigungsgerät** und starte neu, oder
setze `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Setze
`SHRIMPLY_GPU=nvdec` oder `SHRIMPLY_GPU=vaapi`, um Hardware-Dekodierung zu
erzwingen.

Für 3D-Raytracing-Denoising auf Intel-Xe- und neueren GPUs installiere Intels
Level-Zero-GPU-Treiber für Open Image Denoise.
