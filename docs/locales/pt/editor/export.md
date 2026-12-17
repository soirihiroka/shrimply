# Exportar

Clique em **Exportar** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) na barra de cabeçalho
para renderizar a linha do tempo em arquivos de vídeo, animação, áudio ou
legendas.

## Linhas do tempo editáveis

No computador, escolha um formato de linha do tempo em **Exportar → Tipo de arquivo**. Mantenha os arquivos originais com a linha do tempo e vincule-os novamente se forem movidos.

Exporta cortes e links para mídias locais. Omite efeitos, títulos, legendas e sequências aninhadas.

- **Final Cut Pro 7 XML** (`.xml`) — Adobe Premiere Pro, DaVinci Resolve
- **Final Cut Pro XML** (`.fcpxml`) — Final Cut Pro
- **OpenTimelineIO** (`.otio`) — DaVinci Resolve, Kdenlive
- **CMX 3600 EDL** (`.edl`) — Apenas cortes de vídeo. Ative uma única faixa de vídeo. O áudio e os efeitos são omitidos.

<span id="export-types"></span>

## Vídeo e animação

Todos os codecs de vídeo, exceto GIF, PNG animado, PNG, QuickTime Animation e
FFV1, exigem largura e altura de tela pares (divisíveis por 2).

| Codec de vídeo | Contêineres | Codificadores de hardware | Transparência |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux e Windows), VA-API (AMD e Intel no Linux), VideoToolbox (macOS), MediaCodec (Android), WebCodecs (Web) | Não |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux e Windows), WebCodecs (Web) | Não |
| VP8 | MKV, WebM, AVI | CPU (além de WebCodecs onde houver suporte) | MKV e WebM (desktop) |
| VP9 | MP4, MKV, WebM, AVI | CPU (além de WebCodecs onde houver suporte) | MKV e WebM (desktop) |
| ProRes | MOV, MKV, AVI | Somente CPU | Perfis 4444 e 4444 XQ |
| PNG | MOV, MKV, AVI | Somente CPU | Sim |
| QuickTime Animation | MOV | Somente CPU | Sim |
| FFV1 | MP4, MOV, MKV, AVI | Somente CPU | Sim |
| PNG animado | APNG | Somente CPU | Sim |
| GIF | GIF | Somente CPU | Alfa de fundo abaixo de `128` |

H.264, H.265 e AV1 também incluem codificadores de fallback em CPU no desktop, e
o Android pode recorrer a codificadores MediaCodec por software quando fornecidos
pelo dispositivo. No [editor Web](web.md), a caixa de diálogo de exportação
valida resolução e taxa de quadros com base nos recursos WebCodecs do navegador
antes de codificar.

### Exportação de quadro único

Para capturar uma imagem PNG estática no indicador de reprodução atual sem abrir
a caixa de diálogo Exportar, clique com o botão direito em um clipe de vídeo ou
faixa de vídeo na linha do tempo e escolha **Copiar quadro** ou **Salvar
quadro…**.

## Áudio

Para exportar clipes de áudio selecionados diretamente, clique com o botão
direito sobre eles na linha do tempo e escolha **Exportar áudio…**, ou escolha
um formato somente áudio na caixa de diálogo principal **Exportar**:

| Codec de áudio | Arquivos de áudio independentes | Contêineres de vídeo |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | Nenhum | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | Nenhum | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16 bits) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

## Legendas e texto simples

Os contêineres de vídeo podem incorporar fluxos de legendas diretamente
(`MOV_TEXT` em MP4/MOV, `WebVTT` em WebM, `SubRip` em MKV), ou você pode exportar
arquivos de legendas independentes:

| Formato ou opção | Saída |
| --- | --- |
| YTT | Estilização, posicionamento, anotações ruby e intervalos sincronizados do YouTube. |
| ASS | Estilização, posicionamento, rotação e revelações sincronizadas (texto vertical torna-se horizontal). |
| WebVTT | Ênfase, ruby, temporização dentro da legenda, CSS compatível e posicionamento (texto rotacionado torna-se horizontal). |
| SRT | Texto e ênfase (ruby torna-se `base (annotation)`). |
| TXT | Texto simples com quebras de linha e linhas em branco entre as legendas. |
| Faixas | Mescla as faixas ativadas em um único arquivo ou exporta `name-track-N.ext` por faixa (legendas em branco são ignoradas). |

<span id="command-line-rendering"></span>
Para renderização via terminal sem interface gráfica, consulte a [CLI](cli.md#render-a-project).
