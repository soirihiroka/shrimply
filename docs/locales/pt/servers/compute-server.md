# Servidor de computação

Execute os modelos do Shrimply de fala, OCR, segmentação de vídeo, rastreamento
de câmera 3D e geração de vídeo em uma máquina Linux x86-64 local ou remota. Na
interface do editor, os servidores de computação aparecem em
**Configurações → Servidores → Servidores de inferência**.

## Executar com Docker Compose

No Linux x86-64, instale o Docker com Compose. A aceleração por GPU exige o
NVIDIA Container Toolkit e o
[Docker Compose 2.30.0 ou posterior](https://docs.docker.com/reference/compose-file/container-spec/#gpus).

Salve [`compose.yaml`](https://raw.githubusercontent.com/soirihiroka/shrimply/main/compute-server/compose.yaml)
em seu próprio diretório:

```docker-compose
name: server

services:
  server:
    image: ghcr.io/soirihiroka/shrimply-compute:${SHRIMPLY_SERVER_TAG:-tumbleweed}
    gpus: all
    network_mode: host
    environment:
      SHRIMPLY_SERVER_PORT: ${SHRIMPLY_SERVER_PORT:-27487}
    volumes:
      - ./.docker/huggingface:/root/.cache/huggingface
      - ./.docker/pneuma/models:/app/models
    healthcheck:
      test: curl -fso /dev/null http://localhost:$${SHRIMPLY_SERVER_PORT}/
      interval: 10s
      timeout: 3s
      retries: 3
      start_period: 5m
```

Inicie o contêiner:

```console
$ docker compose up -d
```

Os modelos são baixados no primeiro uso em `.docker/huggingface` ao lado de
`compose.yaml`. Coloque os pesos locais de conversão de voz do Pneuma
(`.safetensors` ou `.pth`) em `.docker/pneuma/models`.

### Imagens GPU e CPU

- - CUDA 12.6 é a imagem padrão (`tumbleweed`, ou `dev` para o canal Dev).
- CUDA 13.0 (para GPUs NVIDIA Turing ou mais recentes com driver compatível):

```console
$ SHRIMPLY_SERVER_TAG=tumbleweed-cuda13 docker compose up -d
```

- Remova `gpus: all` de `compose.yaml`. Fala, OCR, segmentação SAM 2 e
  rastreamento de câmera COLMAP executam na CPU; geração de vídeo e VGGT-SLAM
  exigem CUDA.

## Conectar o Shrimply

1. Abra **Configurações → Servidores → Servidores de inferência** e adicione
   `http://127.0.0.1:27487` (ou a URL do host remoto).
2. Selecione o dispositivo ativo (`cuda:0`, `cpu` e assim por diante) em
   **Computação**.

O Compose usa a rede do host e o servidor não possui autenticação integrada;
portanto, restrinja a porta `27487` a clientes confiáveis ou coloque-a atrás de
um proxy autenticado.

## Cargas de trabalho compatíveis

Consulte [IA local](../editor/integrations/local-ai.md) para saber como usar
cada ferramenta no editor e
[Licenças](../licenses.md#compute-server-and-model-weights) para os termos da
AGPLv3 e dos pesos dos modelos.

| Ferramenta do editor | Modelos | Dispositivo |
| --- | --- | --- |
| Transcrever (legendas de fala para texto) | Parakeet, Qwen3 ASR, Whisper, Distil-Whisper | CUDA ou CPU |
| Texto para fala e Gerar fala | Qwen3 TTS, IndexTTS 2 / 2.5 | CUDA ou CPU |
| Modificador de áudio Alteração de voz | Pneuma (pesos locais `.safetensors` / `.pth`) | CUDA ou CPU |
| Seleção de texto na pré-visualização pausada (OCR) | PP-OCRv6-small | CUDA ou CPU |
| Modificador raster Segment Anything 2 | SAM 2.1 (Tiny, Small, Base+, Large) | CUDA ou CPU |
| Rastreamento de câmera 3D em clipes 3D | COLMAP (CUDA ou CPU), VGGT-SLAM (apenas CUDA) | CUDA ou CPU |
| Clipes de geração de vídeo | MiniMax H3, Wan 2.1 / 2.2 | Apenas CUDA |
