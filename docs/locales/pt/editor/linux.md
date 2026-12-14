# Linux

## Requisitos

* Linux x86_64 (Fedora 44 ou equivalente).
* **GPU**: driver Vulkan 1.3. A decodificação/codificação de vídeo por hardware usa NVDEC/NVENC na NVIDIA e VA-API na AMD (Mesa RADV/RadeonSI) e Intel.
* **Áudio**: **PipeWire** ou **PulseAudio** (apenas ALSA não é compatível).

## Instalação

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-nori.flatpakref
```

Pacotes Flatpak manuais (`shrimply-nori-x86_64.flatpak`) também estão disponíveis no [GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## Seleção de GPU

A seleção automática tenta NVDEC, depois VA-API e, por fim, decodificação de vídeo por software. Para escolher um adaptador Vulkan específico, defina **Configurações → Desempenho → Dispositivo de aceleração** e reinicie, ou defina `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Para exigir um backend de vídeo por hardware, defina `SHRIMPLY_GPU=nvdec` ou `SHRIMPLY_GPU=vaapi`.

Para redução de ruído de ray-tracing 3D em GPUs Intel Xe e mais recentes, instale o driver de GPU Level Zero da Intel para o Open Image Denoise.
