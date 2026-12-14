# Linux

## Requisitos

* Linux x86_64 (Fedora 44 o equivalente).
* **GPU**: controlador Vulkan 1.3. La decodificación/codificación de vídeo por hardware utiliza NVDEC/NVENC en NVIDIA y VA-API en AMD (Mesa RADV/RadeonSI) e Intel.
* **Audio**: **PipeWire** o **PulseAudio** (no se admite ALSA por sí solo).

## Instalación

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-nori.flatpakref
```

Los paquetes Flatpak manuales (`shrimply-nori-x86_64.flatpak`) también están disponibles en [GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## Selección de GPU

La selección automática intenta primero NVDEC, luego VA-API y después decodificación de vídeo por software. Para elegir un adaptador Vulkan específico, configura **Configuración → Rendimiento → Dispositivo de aceleración** y reinicia, o define `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Para exigir un motor de vídeo por hardware, define `SHRIMPLY_GPU=nvdec` o `SHRIMPLY_GPU=vaapi`.

Para la eliminación de ruido por trazado de rayos 3D en GPU Intel Xe y posteriores, instala el controlador de GPU Intel Level Zero para Open Image Denoise.
