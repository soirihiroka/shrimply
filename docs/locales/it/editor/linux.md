# Linux

## Requisiti

- **Sistema operativo:** Linux x86-64 (Fedora 44 o equivalente).
- **GPU:** driver Vulkan 1.3, utilizzando NVDEC/NVENC su NVIDIA o VA-API su AMD (Mesa RADV/RadeonSI) e Intel.
- **Audio:** PipeWire o PulseAudio (ALSA da solo non è supportato).
- **Gestore pacchetti:** [Flatpak](https://flatpak.org).

## Installazione con Flatpak

Installa Shrimply Tumbleweed (build rolling da `main`) per il tuo account utente:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-tumbleweed.flatpakref
```

Per installare Shrimply Dev (build di sviluppo attivo da `dev`) insieme a Tumbleweed:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-dev.flatpakref
```

Per aggiornare alle build più recenti:

```console
$ flatpak update dev.shrimply.Shrimply dev.shrimply.Shrimply.Dev
```

### Bundle manuale

I pacchetti standalone `shrimply-x86_64.flatpak` (Tumbleweed) e `shrimply-dev-x86_64.flatpak` (Dev) sono disponibili anche su [GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## Selezione della GPU

Shrimply prova automaticamente NVDEC, poi VA-API e infine la decodifica video
software. Per scegliere un adattatore Vulkan specifico, modifica
**Impostazioni → Prestazioni → Dispositivo di accelerazione** e riavvia, oppure
imposta `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Imposta
`SHRIMPLY_GPU=nvdec` o `SHRIMPLY_GPU=vaapi` per richiedere la decodifica
hardware.

Per il denoising del ray-tracing 3D sulle GPU Intel Xe e più recenti, installa
il driver GPU Level Zero di Intel per Open Image Denoise.
