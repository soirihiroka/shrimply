# Linux

## Configuration requise

- **Système d’exploitation :** Linux x86-64 (Fedora 44 ou équivalent).
- **GPU :** pilote Vulkan 1.3, utilisant NVDEC/NVENC sur NVIDIA ou VA-API sur AMD (Mesa RADV/RadeonSI) et Intel.
- **Audio :** PipeWire ou PulseAudio (ALSA seul n’est pas pris en charge).
- **Gestionnaire de paquets :** [Flatpak](https://flatpak.org).

## Installer avec Flatpak

Installez Shrimply Dev pour votre compte utilisateur :

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-tumbleweed.flatpakref
```

Pour mettre à jour vers la dernière version :

```console
$ flatpak update dev.shrimply.Shrimply
```

### Paquet manuel

Des paquets autonomes `shrimply-x86_64.flatpak` sont également disponibles sur
[GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## Sélection du GPU

Shrimply essaie automatiquement NVDEC, puis VA-API, puis le décodage vidéo
logiciel. Pour choisir un adaptateur Vulkan spécifique, modifiez
**Paramètres → Performances → Périphérique d’accélération** et redémarrez, ou
définissez `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Définissez
`SHRIMPLY_GPU=nvdec` ou `SHRIMPLY_GPU=vaapi` pour exiger le décodage matériel.

Pour le débruitage de ray-tracing 3D sur les GPU Intel Xe et plus récents,
installez le pilote GPU Intel Level Zero pour Open Image Denoise.
