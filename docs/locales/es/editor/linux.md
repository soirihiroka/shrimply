# Linux

## Requisitos

- **SO:** Linux x86-64 (Fedora 44 o equivalente).
- **GPU:** controlador Vulkan 1.3, usando NVDEC/NVENC en NVIDIA o VA-API en AMD (Mesa RADV/RadeonSI) e Intel.
- **Audio:** PipeWire o PulseAudio (no se admite ALSA por sí solo).
- **Gestor de paquetes:** [Flatpak](https://flatpak.org).

## Instalar con Flatpak

Instala Shrimply Tumbleweed (compilaciones continuas desde `main`) para tu cuenta de usuario:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-tumbleweed.flatpakref
```

Para instalar Shrimply Dev (compilaciones de desarrollo activo desde `dev`) junto con Tumbleweed:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-dev.flatpakref
```

Para actualizar a las últimas compilaciones:

```console
$ flatpak update dev.shrimply.Shrimply dev.shrimply.Shrimply.Dev
```

### Paquete manual

También hay paquetes independientes `shrimply-x86_64.flatpak` (Tumbleweed) y `shrimply-dev-x86_64.flatpak` (Dev) disponibles en [GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## Selección de GPU

Shrimply intenta automáticamente NVDEC, luego VA-API y después decodificación de
vídeo por software. Para elegir un adaptador Vulkan específico, cambia
**Configuración → Rendimiento → Dispositivo de aceleración** y reinicia, o define
`SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Define `SHRIMPLY_GPU=nvdec` o
`SHRIMPLY_GPU=vaapi` para exigir decodificación por hardware.

Para la eliminación de ruido por trazado de rayos 3D en GPU Intel Xe y
posteriores, instala el controlador de GPU Intel Level Zero para Open Image
Denoise.
