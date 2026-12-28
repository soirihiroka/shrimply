# Linux

## Requisitos

- **Sistema operacional:** Linux x86-64 (Fedora 44 ou equivalente).
- **GPU:** driver Vulkan 1.3, usando NVDEC/NVENC na NVIDIA ou VA-API na AMD (Mesa RADV/RadeonSI) e Intel.
- **Áudio:** PipeWire ou PulseAudio (apenas ALSA não é compatível).
- **Gerenciador de pacotes:** [Flatpak](https://flatpak.org).

## Instalar com Flatpak

Instale o Shrimply Tumbleweed (compilações contínuas de `main`) para a sua conta de usuário:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-tumbleweed.flatpakref
```

Para instalar o Shrimply Dev (compilações de desenvolvimento ativo de `dev`) junto com o Tumbleweed:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-dev.flatpakref
```

Para atualizar para as compilações mais recentes:

```console
$ flatpak update dev.shrimply.Shrimply dev.shrimply.Shrimply.Dev
```

### Pacote manual

Pacotes independentes `shrimply-x86_64.flatpak` (Tumbleweed) e `shrimply-dev-x86_64.flatpak` (Dev) também estão disponíveis em [GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## Seleção de GPU

O Shrimply tenta automaticamente NVDEC, depois VA-API e, por fim, decodificação
de vídeo por software. Para escolher um adaptador Vulkan específico, altere
**Configurações → Desempenho → Dispositivo de aceleração** e reinicie, ou defina
`SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Defina `SHRIMPLY_GPU=nvdec` ou
`SHRIMPLY_GPU=vaapi` para exigir decodificação por hardware.

Para redução de ruído de ray-tracing 3D em GPUs Intel Xe e mais recentes,
instale o driver de GPU Level Zero da Intel para o Open Image Denoise.
