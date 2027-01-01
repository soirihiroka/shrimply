# Mídia

## Adicionar arquivos e formatos compatíveis

Arraste arquivos para a [Linha do tempo](timeline.md) ou para a Bandeja de
mídia, ou selecione uma faixa e escolha **Adicionar → Importar mídia…** (ou
**Importar legendas…** em uma faixa de legendas). Arquivos de vídeo e áudio vão
para faixas de vídeo ou áudio; arquivos WebVTT vão para faixas de legendas.

### Colar links de mídia

No desktop, cole um link de vídeo do YouTube ou X (Twitter) ou um link direto de arquivo do Pixabay na linha do tempo. **Colar texto** insere o texto original no indicador de reprodução. **Colar mídia** importa um arquivo nessa posição e registra o link público em **URL da fonte** na Bandeja de mídia. Projetos compartilhados enviam o arquivo importado por meio da sincronização normal.

- **YouTube e X** usam o [executável yt-dlp](https://github.com/yt-dlp/yt-dlp#installation) no seu PATH. Para usar uma instalação específica, insira seu caminho absoluto em **Configurações → Integrações → yt-dlp**. O Flatpak usa a instalação do host. Instale o FFmpeg para mesclar áudio e vídeo. Para suporte completo ao YouTube, instale [yt-dlp-ejs e um runtime compatível](https://github.com/yt-dlp/yt-dlp/wiki/EJS), como Deno ou Node.js. Os executáveis oficiais do yt-dlp incluem o yt-dlp-ejs. O Shrimply ignora arquivos de configuração pessoais do yt-dlp e importa um único vídeo gravado.
- O **Pixabay** oferece suporte a arquivos de mídia diretos em `cdn.pixabay.com` e links de download em `pixabay.com/get/`. Páginas de itens do Pixabay não podem ser importadas como mídia.

O Shrimply inicia o yt-dlp instalado a cada colagem de mídia do YouTube ou X. Se um site mudar, [atualize o yt-dlp](https://github.com/yt-dlp/yt-dlp#update) com o gerenciador de pacotes usado para instalá-lo ou execute `yt-dlp -U` para um binário oficial independente. Você pode continuar usando a mesma versão do Shrimply.

### Remuxagem de MKV e WebM

Você pode adicionar arquivos MKV e WebM diretamente à linha do tempo. Ao [importar uma linha do tempo](interchange.md) de outro editor, o Shrimply copia os fluxos para um arquivo MP4 ou MKV compatível. O original permanece no lugar. Se uma cópia puder perder uma faixa, um canal alfa ou dados de pacotes suplementares, a importação é interrompida.

### Formatos compatíveis

| Categoria | Formatos |
| --- | --- |
| Contêineres de vídeo da linha do tempo | MP4, MOV, MKV, WebM |
| Codecs de vídeo | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 e codecs compatíveis com o decodificador por hardware FFmpeg do seu backend de GPU |
| RAW de câmera (complemento desktop) | RED R3D (`.r3d`) e Blackmagic RAW (`.braw`) via [Codecs não livres](integrations/nonfree-codecs.md) |
| Imagens e documentos | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG e PDF |
| Arte em camadas | Photoshop (`.psd`) e Krita (`.kra`, estático ou animado) |
| Áudio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus e WAV |
| Legendas | WebVTT (`.vtt`) |
| Conteúdo 3D | OBJ, GLB, PLY e 3D Gaussian Splatting |
| Cenas procedurais e externas | [Ebi](#ebi-clips) (`.ebi` / `.sanim`), [Blender](integrations/blender.md) (`.blend`) e [Manim](integrations/manim.md) (`.py`) |

Para converter projetos de outros editores de vídeo, consulte
[Importar](interchange.md). Para clipes gerados de fala, vídeo e áudio, consulte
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

Importe arquivos `.obj`, `.glb`, `.ply` ou 3D Gaussian Splatting para uma faixa de vídeo, ou crie uma cena vazia com **Adicionar → Adicionar clipe… → Cena 3D**. Em cenas `.obj`, adicione luzes, planos de solo e primitivas 3D por meio dos [modificadores de Cena 3D](effects.md#modifier-catalog). Para alinhar a câmera 3D a filmagens reais em outra faixa, consulte [Rastreamento de câmera 3D](integrations/local-ai.md#segmentation-tracking-and-ocr).

Selecione um clipe de Cena 3D e abra **Estilo de renderização → Renderizador de cena** para escolher como o Shrimply desenha a cena na pré-visualização e na exportação. **Traçado de raios** é o padrão. Ele oferece suporte a todos os tipos de câmera, iluminação de ambiente, planos de solo, sombras, reflexos e aos shaders PBR, Toon e Profundidade.

Com uma câmera em perspectiva ou ortográfica, escolha **Rasterização** para malhas com teste de profundidade, formas 3D e texto 3D. Esse modo usa iluminação difusa, cores de vértice e texturas de cor base. Para uma câmera rastreada, a projeção deve permanecer em perspectiva durante todo o clipe. Volte para **Traçado de raios** para restaurar as configurações salvas de traçado de raios.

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
