# Edição

Crie um projeto, defina o tamanho da tela e a taxa de quadros e adicione mídias
à linha do tempo.

## Área de trabalho

A **pré-visualização** mostra a edição. A **linha do tempo** organiza os clipes.
Selecione um clipe para alterar suas configurações no **inspetor**.

## Faixas

| Faixa | Conteúdo |
| --- | --- |
| Vídeo | Gravações, imagens, texto e elementos visuais gerados. Faixas superiores são desenhadas sobre as inferiores. |
| Áudio | Sons, gravações e fala gerada. |
| Legendas | Legendas sincronizadas que você pode renderizar ou [exportar separadamente](#captions-and-plain-text). |
| Comentários | Notas na linha do tempo excluídas da pré-visualização e da exportação. |

## Edição na linha do tempo

- Arraste um clipe para movê-lo. Arraste uma borda para apará-lo.
- Pressione <kbd>S</kbd> para dividir no indicador de reprodução ou <kbd>Q</kbd> para aparar em cascata.
- Use **Agrupar** para mover clipes relacionados juntos ou **Recolher sequência**
  para aninhá-los na linha do tempo.

## Mídia e formatos compatíveis

Mova o indicador de reprodução para o tempo inicial desejado, selecione a faixa
de destino e clique em <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="Adicionar"> **Adicionar**
nos controles dessa faixa para escolher
<img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/document-open-symbolic.svg" alt="Importar"> **Importar mídia…**
ou **Importar legendas…**, ou arraste arquivos diretamente para a linha do
tempo. Se várias faixas desse tipo estiverem selecionadas, o arquivo será
inserido em todas elas.

Arquivos de vídeo e áudio só podem ser importados para faixas de vídeo ou áudio.
Arquivos WebVTT só podem ser importados para faixas de legendas. As importações
de MKV e WebM solicitam confirmação antes de remuxar sem perdas para MP4 no
diretório do arquivo de origem. Um arquivo MP4 existente nunca é sobrescrito. A
linha do tempo usa o novo MP4 e, após uma importação bem-sucedida, uma caixa de
diálogo oferece manter ou excluir o original (manter é o padrão; cancelar ou
falhar nunca o exclui).

### Formatos compatíveis

| Tipo | Formatos |
| --- | --- |
| Contêineres de vídeo da linha do tempo | MP4 e MOV |
| Entradas de vídeo que exigem remuxação | MKV e WebM. O Shrimply copia os fluxos compactados para um MP4 e insere esse arquivo. A importação falha para codecs incompatíveis, anexos ou dados suplementares de pacote, como transparência VP9 em WebM. |
| Codecs de vídeo | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 e outros codecs compatíveis com o decodificador de hardware FFmpeg do backend de GPU ativo |
| Camera RAW (complemento opcional) | Blackmagic RAW (`.braw`) e RED (`.r3d`) via [Codecs não livres](integrations/nonfree-codecs.md) |
| Imagens e documentos | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG e PDF |
| Áudio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus e WAV |
| Legendas | WebVTT |
| Imagens em camadas | PSD e Krita |
| Conteúdo 3D | OBJ, GLB e PLY |
| Cenas externas e procedurais | [Blender](integrations/blender.md), [Manim](integrations/manim.md) e [Ebi](#ebi-clips) |

A reprodução e a decodificação de vídeo exigem uma GPU compatível. Consulte os
[requisitos de plataforma](install.md). Para converter linhas do tempo
existentes de outros editores, consulte [Importar](import.md).

### Clipes do Ebi

Arraste um arquivo `.ebi` para uma faixa de vídeo (a extensão antiga `.sanim`
também é aceita). Salvar o script, um módulo importado ou um arquivo de dados
atualiza o clipe. Estenda o clipe se a animação ficar mais longa. Valores
expostos com [`reflect(...)`](../ebi/variables.md#reflected-inputs) aparecem no
inspetor.

Na CLI, use `shrimply ebi get --help` e `shrimply ebi set --help` para
inspecionar ou alterar parâmetros refletidos.

### Criar e gravar mídia

- **Criar mídia:** Use **Adicionar** em um ponto vazio de uma faixa. Novos
  itens terminam antes do próximo clipe. A síntese de fala e a geração de vídeo
  exigem um [servidor de computação](../compute-server/install.md).
- **Gravação de tela:** Em uma faixa de vídeo, abre o seletor de captura do
  sistema e para antes do próximo clipe nessa faixa.
- **Microfone:** Em uma faixa de áudio, grava a partir da entrada padrão.

A reprodução avança durante a gravação, e o clipe gravado começa na posição
original do indicador de reprodução.

## Modificadores, quadros-chave e transições

Os modificadores são executados de cima para baixo. Selecione um clipe para ver
os modificadores disponíveis no inspetor. Use **Colar modificadores** para
reutilizar uma pilha copiada em outro clipe.

- **Quadros-chave e animação:** Adicione um quadro-chave no indicador de
  reprodução e use o gráfico de quadros-chave para ajustar o tempo e a
  suavização. Use [expressões de propriedade](../ebi/expressions.md) para
  animação procedural.
- **Reprodução:** Use **Opções → Reprodução → Taxa de quadros** para limitar a
  frequência com que um clipe visual e suas propriedades com quadros-chave são
  atualizados. Escolha **Nativa** para a cadência habitual da origem. O limite se
  aplica na pré-visualização e na exportação, e o gráfico de quadros-chave mantém
  seu tempo na linha do tempo. O painel Reprodução também oferece velocidade e
  repetição quando compatíveis.
- **Modificadores de vídeo:** Modificadores vetoriais atuam em caminhos e
  modificadores raster atuam em pixels. Um modificador que converte entre os
  dois altera quais modificadores podem vir em seguida.
- **Transições:** Arraste para dentro a partir do canto **superior esquerdo** ou
  **superior direito** de um clipe de vídeo ou áudio para adicionar um fade de
  entrada ou saída, e arraste a alça interna para redimensioná-lo. Para adicionar
  uma transição entre clipes, clique no **topo do corte** onde dois clipes se
  tocam na mesma faixa (remova primeiro fades de borda separados), arraste
  qualquer alça externa para redimensionar ou clique nela para editar as
  configurações no inspetor.

## Exportar

<span id="export-types"></span>

### Vídeo e animação

| Codec de vídeo | Tipos de arquivo | Codificadores de hardware | Transparência |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux e Windows), VA-API (AMD e Intel no Linux), VideoToolbox (macOS), MediaCodec (Android) | Não |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux e Windows) | Não |
| VP8 | MKV, WebM, AVI | Somente CPU | MKV e WebM |
| VP9 | MP4, MKV, WebM, AVI | Somente CPU | MKV e WebM |
| ProRes | MOV, MKV, AVI | Somente CPU | Perfis 4444 e 4444 XQ |
| PNG | MOV, MKV, AVI | Somente CPU | Sim |
| QuickTime Animation | MOV | Somente CPU | Sim |
| FFV1 | MP4, MOV, MKV, AVI | Somente CPU | Sim |
| PNG animado | APNG | Somente CPU | Sim |
| GIF | GIF | Somente CPU | Alfa de fundo abaixo de 128 |

A disponibilidade dos codificadores depende da sua compilação e do dispositivo.
H.264, H.265 e AV1 também possuem codificadores por software. O Android pode usar
codificadores MediaCodec por software para H.264 e H.265 quando o dispositivo os
disponibiliza.

### Áudio

| Codec de áudio | Arquivos de áudio independentes | Contêineres de vídeo |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | Nenhum | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | Nenhum | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16 bits) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

### Legendas e texto simples

| Formato ou opção | Saída |
| --- | --- |
| **YTT** | Estilização, posicionamento, ruby e intervalos sincronizados do YouTube. |
| **ASS** | Estilização, posicionamento, rotação e revelações sincronizadas. Texto vertical torna-se horizontal. |
| **WebVTT** | Ênfase, ruby, temporização dentro da legenda, CSS compatível e posicionamento. Texto rotacionado torna-se horizontal. |
| **SRT** | Texto e ênfase. Ruby torna-se `base (annotation)`. |
| **TXT** | Texto da legenda com quebras de linha e linhas em branco entre legendas. |
| **Faixas** | Mescla as faixas ativadas ou exporta um arquivo por faixa como `name-track-N.extension`. Legendas em branco são ignoradas. |

<span id="command-line-rendering"></span>
Para renderização via terminal sem interface gráfica, consulte a [CLI](cli.md#render-a-project).
