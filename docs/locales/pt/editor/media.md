# Mídia

## Adicionar arquivos e formatos compatíveis

Arraste arquivos para a [Linha do tempo](timeline.md) ou para a Bandeja de
mídia, ou selecione uma faixa e escolha **Adicionar → Importar mídia…** (ou
**Importar legendas…** em uma faixa de legendas). Arquivos de vídeo e áudio vão
para faixas de vídeo ou áudio; arquivos WebVTT vão para faixas de legendas.

### Colar links de mídia

No computador, cole um link na linha do tempo e escolha **Colar texto** ou **Colar mídia**. A mídia importada mantém a URL de origem. YouTube e X usam o [yt-dlp](https://github.com/yt-dlp/yt-dlp#update) instalado localmente. Atualize-o com seu gerenciador de pacotes. Para páginas do Pixabay, escolha o download no navegador.

### Remuxagem de MKV e WebM

Abrir um arquivo `.mkv` ou `.webm` solicita confirmação antes de copiar seus
fluxos sem perdas para um novo `.mp4` na mesma pasta (arquivos `.mp4` existentes
nunca são sobrescritos). Após a inserção, uma caixa de diálogo oferece manter ou
excluir o arquivo original; manter é o padrão, e cancelar ou falhar nunca o
exclui. Arquivos com codecs incompatíveis, anexos ou pacotes alfa VP9 não podem
ser remuxados.

### Formatos compatíveis

| Categoria | Formatos |
| --- | --- |
| Contêineres de vídeo da linha do tempo | MP4 e MOV |
| Entradas de vídeo remuxadas | MKV e WebM (copiados sem perdas para MP4 na importação) |
| Codecs de vídeo | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 e codecs compatíveis com o decodificador por hardware FFmpeg do seu backend de GPU |
| RAW de câmera (complemento desktop) | RED R3D (`.r3d`) e Blackmagic RAW (`.braw`) via [Codecs não livres](integrations/nonfree-codecs.md) |
| Imagens e documentos | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG e PDF |
| Arte em camadas | Photoshop (`.psd`) e Krita (`.kra`, estático ou animado) |
| Áudio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus e WAV |
| Legendas | WebVTT (`.vtt`) |
| Conteúdo 3D | OBJ, GLB, PLY e 3D Gaussian Splatting |
| Cenas procedurais e externas | [Ebi](#ebi-clips) (`.ebi` / `.sanim`), [Blender](integrations/blender.md) (`.blend`) e [Manim](integrations/manim.md) (`.py`) |

Para converter projetos de outros editores de vídeo, consulte
[Importar](import.md). Para clipes gerados de fala, vídeo e áudio, consulte
[IA local](integrations/local-ai.md) e [Google AI](integrations/google-ai.md).

## Krita e imagens em camadas

Clipes PSD e `.kra` expõem alternadores individuais de visibilidade de camada no
Inspetor. Arquivos `.kra` animados usam a taxa de quadros e o intervalo de
reprodução salvos no Krita, incluindo o último quadro:

- Abra **Krita → Modo** no Inspetor para alternar entre **Vídeo** (reproduz
  desenhos por quadro, quadros-chave de opacidade e máscaras animadas de
  Transformação livre) e **Quadro único** (congela o quadro e a máscara de
  transformação ativos quando o arquivo foi salvo, mantendo a duração do clipe e
  os alternadores de camada).
- Links de áudio do Krita são ignorados (importe arquivos de trilha sonora
  separadamente em uma faixa de áudio). Máscaras de deformação (warp), gaiola
  (cage), dissolver (liquify) e malha (mesh) não são compatíveis.

## Clipes do Ebi

Arraste um arquivo `.ebi` para uma faixa de vídeo ou crie um script incorporado
em **Bandeja de mídia → + → Novo arquivo Ebi** (arquivos `.sanim` legados também
funcionam). Salvar o script, um módulo importado ou um arquivo de dados
recarrega o clipe automaticamente:

- Valores declarados com [`reflect(...)`](../ebi/variables.md#reflected-inputs)
  aparecem como controles do Inspetor em Efeito, e valores `export` / `sig` se
  conectam entre clipes em Signals (ou via `shrimply ebi get` e
  `shrimply ebi set`).
- Alterne para **Origem** no Inspetor para editar o script (e ative
  **Pré-visualização** para reproduzir a cena isolada), ou abra
  [Scopes](index.md#scopes-and-audio-monitor) para inspecionar a Árvore de
  elementos Ebi ao vivo e selecionar elementos na tela.
- Marcações nomeadas [`wait_until("cue", at=...)`](../ebi/animation.md#sync-with-narration)
  aparecem ao longo da borda inferior do clipe. Arraste um marcador
  horizontalmente na linha do tempo (ou edite seu carimbo de tempo no Inspetor)
  para ajustar pausas à narração sem deslocar marcações posteriores.

## Conteúdo 3D

Importe arquivos `.obj`, `.glb`, `.ply` ou 3D Gaussian Splatting para uma faixa
de vídeo, ou crie uma cena vazia com **Adicionar → Adicionar clipe… → Cena 3D**.
Em cenas `.obj`, adicione luzes, planos de solo e primitivas 3D pelos
[modificadores de Cena 3D](effects.md#modifier-catalog). Para alinhar a câmera
3D a filmagens reais em outra faixa, consulte
[rastreamento de câmera 3D](integrations/local-ai.md#segmentation-tracking-and-ocr).

## Legendas

Adicione uma faixa de legendas e arraste um arquivo `.vtt` (**Adicionar →
Importar legendas…**), crie marcações manualmente ou transcreva uma faixa de
áudio com [fala para texto de IA local](integrations/local-ai.md#speech-and-voice):

- Selecione um clipe de legenda para editar seu texto e direção de escrita
  (Horizontal, Vertical RTL, Vertical LTR, Rotacionado LTR, Rotacionado RTL) em
  **Texto**.
- Ative substituições de Layout e Aparência por clipe (fonte, escala, cores de
  texto/fundo e estilo de borda) em **Efeito**.
- Defina tamanho da fonte e fundo das legendas para todo o projeto em
  **Configurações → Aparência**, tags de idioma da faixa em **Faixa** e opções
  de saída de legendas em [Exportar](export.md#captions-and-plain-text).
