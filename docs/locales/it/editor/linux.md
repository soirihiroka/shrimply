# Linux

## Requisiti

* Linux x86_64 (Fedora 44 o equivalente).
* **GPU**: driver Vulkan 1.3. La decodifica e la codifica video hardware utilizzano NVDEC/NVENC su NVIDIA e VA-API su AMD (Mesa RADV/RadeonSI) e Intel.
* **Audio**: **PipeWire** o **PulseAudio** (ALSA da solo non è supportato).

## Installazione

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-nori.flatpakref
```

I bundle Flatpak manuali (`shrimply-nori-x86_64.flatpak`) sono disponibili anche su [GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## Selezione della GPU

La selezione automatica prova prima NVDEC, poi VA-API e infine la decodifica video software. Per scegliere un adattatore Vulkan specifico, imposta **Impostazioni → Prestazioni → Dispositivo di accelerazione** e riavvia, oppure imposta `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Per richiedere un backend video hardware, imposta `SHRIMPLY_GPU=nvdec` o `SHRIMPLY_GPU=vaapi`.

Per il denoising del ray-tracing 3D sulle GPU Intel Xe e più recenti, installa il driver GPU Level Zero di Intel per Open Image Denoise.
