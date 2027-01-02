# Modificadores

Modificadores alteram a aparência ou o som de um clipe. Selecione um clipe e abra **Efeito**
no inspetor para adicionar um modificador e ajustar suas configurações.

## Como os modificadores se combinam

Cada modificador atua sobre o resultado do que está acima dele. Para criar um plano de fundo
para um título, use **Correção de cor** para realçar os tons quentes de um pôr do sol,
**Corte de imagem** para enquadrar o sol e **Desfoque gaussiano** para suavizar os detalhes atrás
do texto.

![O mesmo pôr do sol em cada etapa, da captura original para cores mais quentes, um recorte quadrado e um desfoque suave.](../img/editor-modifier-stages.svg)

Os modificadores disponíveis dependem do clipe e dos efeitos já aplicados. **Vetorizar** transforma uma imagem em caminhos para efeitos vetoriais e [transições](transitions.md#visual-intros-and-outros). Você pode adicionar **Desfoque gaussiano**, **Inverter** e outros efeitos de pixel diretamente a texto e formas. A origem permanece editável. Coloque efeitos de caminho, como **Caminho tremido**, antes do primeiro efeito de pixel. Mover **Transformação** antes ou depois de um desfoque altera se você dimensiona o desenho limpo ou o resultado desfocado.

Use **Rasterizar** quando quiser escolher a grade de amostragem. Ele também funciona em imagens e vídeos. Defina os dois valores de **Tamanho** de forma independente. Por exemplo, em uma tela de 1920 × 1080, uma grade de 320 × 270 com superamostragem **Mais próximo** dá a cada amostra um retângulo de 6 × 4. Use **Pixelizar** para controles diretos de tamanho de bloco.

**Proporção de pixel** mostra a largura de uma amostra dividida por sua altura neste ponto da pilha. Alterá-la edita a escala horizontal do próximo **Transformação**, adicionando um Transformar centralizado se necessário. Editar essa escala ou a grade de amostragem atualiza a proporção. Nenhum valor de alongamento separado é salvo. Para uma transformação inclinada, mascarada ou controlada por expressão, edite a transformação diretamente.

Para reutilizar um efeito, escolha **Copiar** no cartão dele e depois **Colar modificadores** no clipe de destino. **Substituir propriedades** (<kbd>Ctrl+Shift+V</kbd> / <kbd>⌘⇧V</kbd>) substitui todas as propriedades e modificadores no clipe de destino.

**Animar um fantoche Inochi2D a partir de vídeo**

1. Inicie um servidor de computação. A captura facial usa PyTorch no dispositivo selecionado e prefere uma GPU CUDA quando disponível. Para um servidor de desenvolvimento local, execute `make dev-compute-server`. A primeira configuração baixa e verifica os pesos. A imagem do servidor já os inclui para uso offline.
2. No editor de desktop, selecione um vídeo e adicione **Inochi2D** como seu primeiro modificador ativado. Escolha **Servidor de captura** antes de selecionar um modelo. O padrão é executado em localhost. Um servidor remoto recebe quadros JPEG redimensionados do vídeo, incluindo o fundo. Use apenas um servidor em que você confia.
3. Escolha um arquivo `.inp` ou `.inx` em **Modelo**. O fantoche substitui a imagem do vídeo. Desative o modificador para ver o original novamente.

O rosto mais nítido em cada quadro controla os parâmetros correspondentes de cabeça, olhos, sobrancelhas e boca. Nomes convencionais como `Head:: Yaw-Pitch`, `Eye:: Left:: Blink` e `Mouth:: Shape` funcionam automaticamente. Use **Intensidade da expressão** para ajustar o movimento e anime com quadros-chave **Física** para liberar ou reiniciar o movimento secundário.

O fantoche tem sua própria transformação. A posição é um deslocamento a partir do centro da tela. O dimensionamento redesenha a malha na resolução de saída. Detalhes finos ainda dependem das texturas do modelo.

A pré-visualização pode mostrar a pose de repouso ou o quadro resolvido mais recente enquanto a captura e a simulação são executadas. O editor armazena em cache o movimento facial localmente para reutilização entre fantoches. Reenquadrar o fantoche mantém a captura e a simulação intactas. A exportação aguarda a pose solicitada. Se a primeira captura falhar, verifique o servidor e o modelo, depois desative e ative o modificador para tentar novamente.

Com a [CLI](cli.md), passe o modelo ao adicionar o modificador. Substitua o projeto, o ID do clipe e o caminho do arquivo pelos seus. Remova `--dry-run` para aplicá-lo.

```sh
shrimply --project shot.shrimplydb clips add-modifier --item-id "$CLIP_ID" --modifier Inochi2D --index 0 --model /path/to/avatar.inx --dry-run
```

Para controle direto sobre parâmetros individuais do rig e controladores de física, consulte [Inochi2D no Ebi](../ebi/elements/media.md).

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

### Atenuação automática de áudio

Selecione o clipe e defina a **Função** em **Reprodução** ou, para geradores e teclados, em **Saída**. Use **Principal** para a narração e **Fundo** para a música. Na reprodução e na exportação, o fundo diminui 12 dB quando o áudio principal é audível. O volume permanece baixo em pausas curtas e volta gradualmente ao normal em silêncios mais longos.

Ao importar, músicas com artista e capa ou com artista, álbum e número da faixa recebem a função de fundo. Gravações, arquivos marcados como fala e arquivos com dados insuficientes recebem a função principal. Você pode alterar a função a qualquer momento.

## Cache de renderização

Em vez de um menu separado de proxies, adicione um modificador Cache no ponto da pilha visual
ou de áudio que você deseja pré-renderizar:

- Em clipes visuais rasterizados, adicione Cache, escolha uma predefinição H.265 (Compacto, Equilibrado,
  Alto ou Sem perdas) e clique em **Pré-renderizar** (ou **Renderizar novamente** após alterações anteriores na pilha).
- Em clipes de áudio, adicione Cache, escolha Opus (Compacto, Equilibrado, Alto) ou FLAC
  Sem perdas e clique em **Pré-renderizar** / **Renderizar novamente**.

## Três formas de mascarar

| Abordagem | Como configurar | Uso típico |
| --- | --- | --- |
| Máscara de cabeçalho de cartão | Clique no ícone Máscara no cabeçalho de Composição (em saída rasterizada) ou de qualquer cartão de modificador rasterizado que não seja Cache. | Restringir a opacidade ou um único efeito (como desfoque ou gradação de cor) a um Retângulo, Elipse ou Polígono desenhado na tela com controles de difusão, arredondamento e inversão. |
| Modificador Máscara de clipe para clipe | Adicione o modificador rasterizado Máscara e arraste seu botão **Origem** do inspetor para outro clipe visual na linha do tempo. | Usar texto animado, formas, vídeo ou uma cena do Ebi em outra faixa como fosco alfa ou luma ao vivo. |
| Segment Anything 2 | Adicione Segment Anything 2 (ou Preenchimento transparente), posicione pontos de primeiro plano/fundo ou uma caixa na tela de pré-visualização e clique em **Analisar**. | Rastrear e isolar objetos em movimento ao longo dos quadros de vídeo usando um [Servidor de inferência](../servers/compute-server.md). |

## Catálogo de modificadores

| Estágio ou faixa | Modificadores |
| --- | --- |
| Cena 3D (`.obj`) | Solo, Luz pontual, Sol, Objeto 3D, Forma 3D, Texto 3D |
| Vetor | Transformar, Opacidade, Repetir, Caminho tremido, Deslocamento de caminho (somente Pintura), HSV, Máscara de texto (somente Texto) |
| Raster: transformação e limites | Transformar, Corte de imagem (porcentagem ou pixels), Pino de canto, Limites de textura, Amostragem, Distorção de lente, Tremor de câmera |
| Raster: cor e tom | Correção de cor, Gradação de cor, Curvas de cor, Transformação de espaço de cor, LUT, Misturador de canais, Duotone, Inverter, Posterizar, Limiar, Pontilhamento |
| Raster: desfoque, brilho e nitidez | Desfoque gaussiano, Desfoque direcional, Desfoque radial, Desfoque de zoom, Desfoque bokeh, Tilt-shift, Nitidez, Brilho, Vinheta |
| Raster: iluminação | Reflexo de lente, Raios anamórficos, Explosão estelar, Halação, Raios de luz, Vazamentos de luz, Varredura de luz |
| Raster: tempo e redução de ruído | Eco, Deslocamento temporal, Redução de ruído de vídeo |
| Raster: recorte, máscaras e cache | Opacidade, Chroma key, Luma key, Máscara, Segment Anything 2, Preenchimento transparente, Contorno alfa, Sombra projetada, Cache |
| Raster: estilizar e distorcer | Kuwahara, Mosaico, Pontos, Meio-tom, CRT, Ruído, Aberração cromática, Detecção de bordas, Relevo, Erosão, Olho de peixe, Redemoinho, Saliência, Onda, Espelho, Caleidoscópio, Mapa de deslocamento, Deslocamento turbulento, Glitch |
| Áudio | Cache, Ganho, Panorâmica, Tom, Redução de ruído (RNNoise / DeepFilterNet), EQ de 3 bandas, Filtro, Noise gate, Largura estéreo, Tremolo, Bitcrusher, Chorus, Compressor, Limitador, Reverberação, Close up, Microfone de telefone, Eco, Distorção, [Alteração de voz](integrations/local-ai.md#speech-and-voice) |

Para um zoom rápido com bordas coloridas, adicione **Desfoque de zoom** e aumente **Separação de cores**. Mova **Centro** para o ponto que deve permanecer nítido. Para adicionar reflexos de uma fonte de luz, posicione **Reflexo de lente** sobre ela. **Rastros anamórficos** e **Brilho em estrela** captam áreas brilhantes no clipe. Aumente **Limiar** para isolar os realces mais brilhantes.

Em **Curvas de cor**, escolha um canal e arraste os pontos verticalmente. RGB e os canais de cor individuais têm cinco níveis de entrada fixos. As três curvas de matiz têm seis pontos ao redor do círculo cromático. Cada canal mantém suas alterações quando você alterna para outro. Anime pontos individuais ou use **Mistura** para atenuar toda a correção.

Para controlar **Mapa de deslocamento** com outro clipe, arraste **Origem** para esse clipe na linha do tempo. O vermelho controla o deslocamento horizontal e o verde controla o deslocamento vertical. Áreas cinza-médio e transparentes mantêm a imagem no lugar. **Fase** gira a direção do deslocamento. Limpe a origem para retornar ao mapa procedural.

Três modificadores usam quadros anteriores do mesmo clipe, incluindo os efeitos acima deles na pilha. No início de um clipe, eles usam apenas os quadros disponíveis.

- **Eco** mescla cópias anteriores do clipe. Defina **Intervalo em quadros** para a distância entre as cópias e **Decaimento** para a rapidez com que o rastro desaparece.
- **Deslocamento temporal** percorre quadros anteriores pela imagem. **Ângulo** controla a direção e **Quadros** limita o atraso.
- **Redução de ruído de vídeo** alinha até quatro quadros anteriores e suaviza pixels próximos dentro de cada quadro. Diminua **Limiar** para preservar mais detalhes. Defina **Intensidade temporal** como zero para filtragem espacial apenas. O renderizador de desktop usa fluxo óptico. O navegador busca movimento dentro de um pixel.

Cada quadro adicional consome memória. Se uma pilha exceder o orçamento do renderizador, reduza **Quadros** ou **Cópias**, ou pré-renderize os efeitos anteriores com **Cache**.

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

Selecionar um clipe Paint (criado em **Adicionar → Adicionar clipe… → Pintura**) adiciona ferramentas de desenho
vetorial à barra esquerda do painel de Pré-visualização:

| Ferramenta | Atalho | Ação |
| --- | --- | --- |
| Caneta | <kbd>B</kbd> | Desenha traços vetoriais (<kbd>[</kbd> / <kbd>]</kbd> redimensiona o pincel; amostras escolhem uma textura de pincel). |
| Preenchimento | <kbd>F</kbd> | Preenche áreas fechadas. |
| Borracha | <kbd>E</kbd> | Apaga segmentos de traço. |
| Ajustar pontos | Segurar <kbd>Ctrl</kbd> | Remodela pontos de controle em traços existentes. |
| Transformar traço | <kbd>T</kbd> | Move, redimensiona ou gira os traços selecionados. |
| Papel cebola | −1 / +1 | Sobrepõe quadros Paint adjacentes para animação quadro a quadro. |
