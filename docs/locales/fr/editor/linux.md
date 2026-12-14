# Linux

## Configuration requise

* Linux x86_64 (Fedora 44 ou équivalent).
* **GPU** : pilote Vulkan 1.3. Le décodage et l’encodage vidéo matériels utilisent NVDEC/NVENC sur NVIDIA et VA-API sur AMD (Mesa RADV/RadeonSI) et Intel.
* **Audio** : **PipeWire** ou **PulseAudio** (ALSA seul n’est pas pris en charge).

## Installation

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-nori.flatpakref
```

Des paquets Flatpak manuels (`shrimply-nori-x86_64.flatpak`) sont également disponibles sur [GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## Sélection du GPU

La sélection automatique essaie NVDEC, puis VA-API, puis le décodage vidéo logiciel. Pour choisir un adaptateur Vulkan spécifique, définissez **Paramètres → Performances → Périphérique d’accélération** et redémarrez, ou définissez `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Pour imposer un moteur vidéo matériel, définissez `SHRIMPLY_GPU=nvdec` ou `SHRIMPLY_GPU=vaapi`.

Pour le débruitage de ray-tracing 3D sur les GPU Intel Xe et plus récents, installez le pilote GPU Intel Level Zero pour Open Image Denoise.
