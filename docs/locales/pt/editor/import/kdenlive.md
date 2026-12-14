# Kdenlive

Abrir um arquivo `.kdenlive` converte a linha do tempo ativa em um novo projeto
do Shrimply. Essa conversão é unidirecional. A importação usa os caminhos de mídia
originais e ignora proxies. Consulte [Importar](../import.md#media-handling-on-import) para saber como arquivos MKV e WebM são tratados.

Apenas as linhas **Compatível** e **Aproximado** abaixo são convertidas; todo
o restante é omitido.

## Projeto e linha do tempo

| Recurso do Kdenlive | Status | O que você obtém |
| --- | --- | --- |
| Taxa de quadros e tamanho da tela | Compatível | Obtidos a partir do perfil do projeto. |
| Proporção de pixel, modo de varredura, metadados de cor, nome do perfil e configurações de áudio | Não importado | O Shrimply mantém seus próprios padrões. |
| Nome do projeto | Aproximado | O nome do arquivo `.kdenlive`. O título do projeto do Kdenlive é ignorado. |
| Ordem das faixas de vídeo e áudio | Compatível | Faixas pretas e faixas de pré-visualização da linha do tempo são descartadas. |
| Estado de ativação da faixa | Compatível | A configuração de ocultação do Kdenlive (áudio, vídeo ou ambos) torna-se o estado ativado/desativado da faixa. |
| Nomes de faixa, bloqueios, altura, recolhimento, direcionamento e efeitos de faixa | Não importado | Descartados. |
| Lacunas, posições dos clipes, cortes de entrada/saída e durações de origem | Compatível | Posições, lacunas e cortes seguem a taxa de quadros do projeto. |
| Ambas as pistas de uma mesma faixa do Kdenlive | Aproximado | Cada pista não vazia torna-se uma faixa própria. Mixagens entre pistas são descartadas. |
| Sequências aninhadas | Aproximado | Sequências usadas na linha do tempo tornam-se sequências recolhidas. Sequências não utilizadas no compartimento e legendas dentro de sequências aninhadas ficam de fora. |
| Mixagens, crossfades, wipes e composições | Não importado | Descartados. |
| Marcadores da linha do tempo e marcadores de clipe | Aproximado | Tornam-se comentários com seu texto. A duração do intervalo é mantida. Marcadores pontuais tornam-se comentários de um quadro. Marcadores de clipe seguem os cortes e a velocidade daquela cópia, incluindo reprodução reversa. Marcadores dentro de uma sequência aninhada aparecem na linha do tempo ativa. Comentários sobrepostos vão para faixas separadas. Um clipe que contém áudio e vídeo gera um único comentário. As cores das categorias usam a paleta do Shrimply. Os comentários não se movem se você editar o clipe de origem posteriormente. |
| Grupos de clipes, zonas, notas, pastas do compartimento, miniaturas e clipes não utilizados do compartimento | Não importado | Descartados. |
| Guias de pré-visualização e estado da interface do editor | Não importado | Descartados. |

## Mídia e geradores

| Origem no Kdenlive | Status | O que você obtém |
| --- | --- | --- |
| Arquivos de vídeo e áudio | Compatível | Importados com o fluxo de vídeo ou áudio selecionado. A reprodução ainda depende do suporte de mídia do Shrimply. |
| JPEG, PNG, WebP, BMP, TIFF, GIF, SVG e PDF | Compatível | Importados como imagens. Um PDF usa sua primeira página. |
| Imagens em camadas do Krita e PSD | Compatível | As camadas são importadas. O redimensionamento usa interpolação por vizinho mais próximo. |
| Velocidade constante, reprodução reversa e preservação de tom | Compatível | Velocidade, reverso e trava de tom são importados, incluindo cortes em modo reverso. |
| Velocidade variável (remapeamento de tempo) | Não importado | Rampas de velocidade ficam de fora. |
| Dimensões de origem, seleção de fluxo e rotação da mídia | Compatível | Importadas quando o arquivo as registra. |
| Proxies | Aproximado | O arquivo original é usado. O proxy é ignorado. |
| Cor sólida | Compatível | Importada como um fundo sólido, incluindo transparência. |
| Barras de cor | Aproximado | Importadas como o Padrão de Teste estático do Shrimply. Os estilos de barra do Kdenlive não correspondem, portanto o estilo escolhido é descartado. |
| Ruído branco | Aproximado | Importado como vídeo e áudio de ruído branco do Shrimply. O padrão do ruído e a imagem estéreo não são reproduzidos, e um início cortado pode ficar desalinhado. |
| Contador, incluindo seu bipe | Aproximado | Direção, estilo de texto, contagem drop-frame, cortes e o fundo cinza tornam-se texto animado. Os tons de bipe tornam-se clipes senoidais separados de 1 kHz com duração de um quadro. A fonte pode ser diferente. Os anéis, a mira e a varredura do fundo do relógio ficam de fora. |
| Outros geradores e listas de reprodução | Não importado | Mantidos como caminhos de mídia que o Shrimply pode não reproduzir. |
| Clipes de título e modelos de título | Não importado | Ficam de fora. |
| Sequências de imagens e apresentações de slides | Não importado | A temporização da apresentação de slides fica de fora. |
| Marcadores de mídia ausente | Não importado | Permanecem ausentes. O Shrimply mantém o caminho salvo. |

Clipes de barras de cor, ruído branco e contador geralmente são armazenados em
arquivos `.mlt` separados ao lado do projeto. Esses arquivos precisam estar
legíveis durante a importação. Após a conversão, o item do Shrimply não precisa
mais do arquivo do gerador.

## Efeitos de vídeo

Apenas efeitos ativados em um clipe da linha do tempo são importados. Efeitos
no clipe do compartimento, na faixa ou na sequência são ignorados.

| Efeito do Kdenlive | Status | O que você obtém |
| --- | --- | --- |
| Transformar | Aproximado | Posição, escala, rotação, âncora, opacidade e seus quadros-chave são importados, incluindo escala não uniforme. Transformações empilhadas são combinadas. Cisalhamento e recorte no meio de uma pilha podem ficar imprecisos. |
| Modos de mesclagem Normal e Tela (Screen) | Compatível | Outros modos de mesclagem tornam-se Normal. |
| Recortar | Aproximado | Um recorte retangular animado é importado. Preenchimento arredondado, circular ou colorido torna-se um retângulo simples. Um recorte após rotação pode seguir a origem sem rotação. |
| Desfoque gaussiano | Aproximado | O desfoque apenas de cor ou apenas de alfa é mantido. Qualquer outra escolha de canal desfoca toda a imagem. |
| Chroma key | Aproximado | A cor-chave e a variância (mapeada para a similaridade do Shrimply, incluindo animação) são importadas. Uma cor-chave animada torna-se uma única cor. Outras configurações usam os padrões do Shrimply. |
| Saturação | Compatível | Importada como correção de cor, incluindo animação. |
| Deslocamento de matiz | Compatível | Importado como correção de cor, incluindo animação. |
| Lift / gamma / ganho | Aproximado | O canal vermelho torna-se brilho, gama e valor. Diferenças entre canais são descartadas. |
| Fade de ou para preto | Compatível | Importado como fade in ou fade out do clipe. |
| Correção seletiva de cor | Não importado | Descartada. |
| Todos os outros efeitos de vídeo | Não importado | Descartados. |

## Máscaras de efeito

| Máscara do Kdenlive | Status | O que você obtém |
| --- | --- | --- |
| Formas alfa retangulares e elípticas | Aproximado | Cobre Recortar, Desfoque gaussiano, Chroma key, Saturação, Deslocamento de matiz e Lift / gamma / ganho. A máscara é aplicada a cada modificador no grupo. |
| Outras formas de máscara, modos, grupos aninhados ou grupos com outros efeitos | Não importado | A máscara e os efeitos agrupados ficam de fora. |

## Efeitos de áudio

| Recurso de áudio do Kdenlive | Status | O que você obtém |
| --- | --- | --- |
| Fade in e fade out de clipe | Compatível | Importados como fades de áudio. |
| Ganho constante | Compatível | Importado como um modificador de ganho em decibéis. |
| Volume animado | Compatível | Quadros-chave de nível tornam-se um modificador de ganho. |
| Todos os outros efeitos de áudio | Não importado | Descartados. |
| Efeitos de áudio da faixa e mixagem | Não importado | Ficam de fora. Apenas efeitos no clipe são importados. |

## Legendas

| Recurso de legendas do Kdenlive | Status | O que você obtém |
| --- | --- | --- |
| Legendas na sequência ativa (ASS) | Aproximado | Temporização, texto, quebras de linha e espaços rígidos são importados. |
| Legendas ocultas | Compatível | Uma faixa de legendas oculta permanece desativada. |
| Fontes, contornos, posição e outros estilos | Aproximado | Substituídos por uma legenda centralizada na parte inferior. |
| Legendas em sequências aninhadas e outros formatos de legenda | Não importado | Ficam de fora. |

## Quando a importação para

A importação não grava nada se a estrutura do projeto for inválida ou se um
efeito compatível ou um arquivo anexado necessário estiver malformado. Isso inclui
um arquivo de projeto corrompido, taxa de quadros ou linha do tempo ausente,
valores inválidos em um efeito compatível e um PDF, imagem em camadas, arquivo
de legenda ou arquivo de gerador ilegível.

Fontes MKV e WebM ausentes interrompem a importação. Outras mídias ausentes
podem permanecer offline durante a importação e aparecerão como ausentes
durante a reprodução.
