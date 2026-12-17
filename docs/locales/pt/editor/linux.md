# Linux

## Requisitos

- **Sistema operacional:** Linux x86-64 (Fedora 44 ou equivalente).
- **GPU:** driver Vulkan 1.3, usando NVDEC/NVENC na NVIDIA ou VA-API na AMD (Mesa RADV/RadeonSI) e Intel.
- **Áudio:** PipeWire ou PulseAudio (apenas ALSA não é compatível).
- **Gerenciador de pacotes:** [Flatpak](https://flatpak.org).

## Instalar com Flatpak

Instale o Shrimply Dev para sua conta de usuário:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-tumbleweed.flatpakref
```

Para atualizar para a compilação mais recente:

```console
$ flatpak update dev.shrimply.Shrimply
```

### Pacote manual

Pacotes autônomos `shrimply-x86_64.flatpak` também estão disponíveis no
[GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## Seleção de GPU

O Shrimply tenta automaticamente NVDEC, depois VA-API e, por fim, decodificação
de vídeo por software. Para escolher um adaptador Vulkan específico, altere
**Configurações → Desempenho → Dispositivo de aceleração** e reinicie, ou defina
`SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Defina `SHRIMPLY_GPU=nvdec` ou
`SHRIMPLY_GPU=vaapi` para exigir decodificação por hardware.

Para redução de ruído de ray-tracing 3D em GPUs Intel Xe e mais recentes,
instale o driver de GPU Level Zero da Intel para o Open Image Denoise.
