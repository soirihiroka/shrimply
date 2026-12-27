# Modificadores

Modificadores alteram a aparência ou o som de um clipe. Selecione um clipe e abra **Efeito**
no inspetor para adicionar um modificador e ajustar suas configurações.

## Como os modificadores se combinam

Cada modificador atua sobre o resultado do que está acima dele. Para criar um plano de fundo
para um título, use **Correção de cor** para realçar os tons quentes de um pôr do sol,
**Recorte** para enquadrar o sol e **Desfoque gaussiano** para suavizar os detalhes atrás
do texto.

![O mesmo pôr do sol em cada etapa, da captura original para cores mais quentes, um recorte quadrado e um desfoque suave.](../img/editor-modifier-stages.svg)

Os modificadores disponíveis dependem do clipe e dos efeitos já aplicados.
**Vetorizar** transforma uma imagem em caminhos para efeitos vetoriais e
[transições](transitions.md#visual-intros-and-outros). **Rasterizar** transforma
conteúdos como formas ou cenas 3D em pixels para efeitos como desfoque.

Para reutilizar um efeito, escolha **Copiar** em seu cartão e depois **Colar modificadores** no
clipe de destino. **Substituir propriedades** (<kbd>Ctrl+Shift+V</kbd> / <kbd>⌘⇧V</kbd>)
substitui todas as propriedades e modificadores no clipe de destino.

## Cartões de clipe integrados

Acima da pilha de modificadores, os clipes visuais oferecem cartões fixos:

- Reprodução controla a velocidade (frações exatas; valores negativos reproduzem ao contrário),
  a limitação de taxa de quadros (Nativa ou uma taxa personalizada aplicada tanto aos visuais quanto aos
  quadros-chave) e o modo de repetição (Repetir, Pingue-pongue, Manter ou Vazio).
- Estabilização oferece estabilização de câmera L1 e MeshFlow (desativada quando um
  fluxo de vídeo com máscara alfa está ativo).
- Composição controla visibilidade, sobreamostragem, opacidade, modo de mesclagem e uma
  máscara alfa no nível do cartão.
- Transformação e Desfoque de movimento definem posição, escala, rotação, ponto de ancoragem,
  ângulo do obturador, fase e contagem de amostras.

Clipes de áudio importados começam com um modificador Ganho em 0 dB, a menos que um
[projeto importado](interchange.md) especifique outro nível. Você pode reordená-lo, desativá-lo
ou excluí-lo como qualquer outro modificador.

## Cache de renderização

Em vez de um menu separado de proxies, adicione um modificador Cache no ponto da pilha visual
ou de áudio que você deseja pré-renderizar:

- Em clipes visuais rasterizados, adicione Cache, escolha uma predefinição H.265 (Compacto, Equilibrado,
  Alto ou Sem perdas) e clique em **Assar** (ou **Reassar** após alterações anteriores na pilha).
- Em clipes de áudio, adicione Cache, escolha Opus (Compacto, Equilibrado, Alto) ou FLAC
  Sem perdas e clique em **Assar** / **Reassar**.

## Três formas de mascarar

| Abordagem | Como configurar | Uso típico |
| --- | --- | --- |
| Máscara de cabeçalho de cartão | Clique no ícone Máscara no cabeçalho de Composição (em saída rasterizada) ou de qualquer cartão de modificador rasterizado que não seja Cache. | Restringir a opacidade ou um único efeito (como desfoque ou gradação de cor) a um Retângulo, Elipse ou Polígono desenhado na tela com controles de difusão, arredondamento e inversão. |
| Modificador Máscara de clipe para clipe | Adicione o modificador rasterizado Máscara e arraste seu botão **Origem** do inspetor para outro clipe visual na linha do tempo. | Usar texto animado, formas, vídeo ou uma cena do Ebi em outra faixa como fosco alfa ou luma ao vivo. |
| Segment Anything 2 | Adicione Segment Anything 2 (ou Preenchimento transparente), posicione pontos de primeiro plano/fundo ou uma caixa na tela de pré-visualização e clique em **Analisar**. | Rastrear e isolar objetos em movimento ao longo dos quadros de vídeo usando um [Servidor de inferência](../servers/compute-server.md). |

## Catálogo de modificadores

| Etapa ou faixa | Modificadores |
| --- | --- |
| Cena 3D (`.obj`) | Chão, Luz pontual, Sol, Objeto 3D, Forma 3D, Texto 3D |
| Vetor | Transformação, Opacidade, Repetir, Caminho tremido, Deslocamento de caminho (somente Paint), HSV, Máscara de texto (somente Texto) |
| Raster: transformação e limites | Transformação, Recorte (porcentagem ou pixels), Fixar cantos, Limites de textura, Amostragem, Distorção de lente |
| Raster: cor e tom | Correção de cor, Gradação de cor, Misturador de canais, Duotono, Inverter, Posterizar, Limiar, Pontilhamento |
| Raster: desfoque, brilho e nitidez | Desfoque gaussiano, Desfoque direcional, Desfoque radial, Desfoque de zoom, Nitidez, Brilho, Vinheta |
| Raster: chroma, foscos e cache | Opacidade, Chroma key, Luma key, Máscara, Segment Anything 2, Preenchimento transparente, Contorno alfa, Sombra projetada, Cache |
| Raster: estilizar e deformar | Kuwahara, Mosaico, Meio-tom, CRT, Ruído, Aberração cromática, Detecção de bordas, Relevo, Erodir, Olho de peixe, Redemoinho, Saliência, Onda, Espelho, Caleidoscópio, Mapa de deslocamento |
| Áudio | Cache, Ganho, Pan, Tom, Redução de ruído (RNNoise / DeepFilterNet), EQ de 3 bandas, Filtro, Noise gate, Largura estéreo, Tremolo, Bitcrusher, Chorus, Compressor, Limitador, Reverberação, Close up, Microfone de telefone, Eco, Distorção, [Mudança de voz](integrations/local-ai.md#speech-and-voice) |

## Quadros-chave, curvas e expressões

Propriedades animáveis no inspetor possuem alternadores de Quadros-chave e Expressão:

- O gráfico de quadros-chave edita valores escalares no modo RawValue, velocidade espacial ou de cor
  no modo Speed e escolhas discretas no modo Step, com 73 predefinições de aceleração
  (Manim Smooth por padrão) e copiar e colar quadros-chave com <kbd>Ctrl+C</kbd> / <kbd>Ctrl+V</kbd>
  (<kbd>⌘C</kbd> / <kbd>⌘V</kbd>).
- O alternador de código ao lado de uma propriedade avalia uma [expressão do Ebi](../ebi/expressions.md)
  a partir do `value` atual da propriedade (como `value + sin(t * 4) * 20`) e
  pode rotear sinais entre clipes em Sinais.

## Clipes e ferramentas Paint

Selecionar um clipe Paint (criado em **Adicionar → Adicionar clipe… → Paint**) adiciona ferramentas de desenho
vetorial à barra esquerda do painel de Pré-visualização:

| Ferramenta | Atalho | Ação |
| --- | --- | --- |
| Caneta | <kbd>B</kbd> | Desenha traços vetoriais (<kbd>[</kbd> / <kbd>]</kbd> redimensiona o pincel; amostras escolhem uma textura de pincel). |
| Preenchimento | <kbd>F</kbd> | Preenche áreas fechadas. |
| Borracha | <kbd>E</kbd> | Apaga segmentos de traço. |
| Ajustar pontos | Segurar <kbd>Ctrl</kbd> | Remodela pontos de controle em traços existentes. |
| Transformar traço | <kbd>T</kbd> | Move, redimensiona ou gira os traços selecionados. |
| Papel cebola | −1 / +1 | Sobrepõe quadros Paint adjacentes para animação quadro a quadro. |
