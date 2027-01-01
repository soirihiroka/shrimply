# Kdenlive

O Shrimply importa e exporta arquivos de projeto do Kdenlive (`.kdenlive`, MLT
XML). A importação usa os caminhos de mídia originais e ignora proxies; a
exportação grava um projeto `.kdenlive` autônomo referenciando seus arquivos de
mídia locais. Consulte [Intercâmbio de linha do tempo](../interchange.md#media-handling)
para saber como caminhos de mídia, MKV e WebM são tratados.

Apenas as linhas **Compatível** e **Aproximado** são transferidas; todo o
restante é omitido.

## Projeto e linha do tempo

| Recurso do Kdenlive | Importar | Exportar | Notas |
| --- | --- | --- | --- |
| Taxa de quadros e tamanho da tela | Compatível | Compatível | Lidos e gravados no `<profile>` do MLT. |
| Proporção de pixel, modo de varredura, metadados de cor, nome do perfil e configurações de áudio | Não importado | Não exportado | O Shrimply mantém seus próprios padrões na importação e grava metadados progressivos de pixel quadrado 709 na exportação. |
| Nome do projeto | Aproximado | Compatível | A importação usa o nome do arquivo `.kdenlive`; a exportação grava o nome do projeto do Shrimply no trator da sequência principal. |
| Ordem das faixas de vídeo e áudio | Compatível | Compatível | Faixas pretas e de pré-visualização da linha do tempo são ignoradas na importação; a exportação cria uma `black_track` padrão mais tratores de faixa de áudio e vídeo. |
| Estado de ativação da faixa | Compatível | Compatível | Mapeado de e para o atributo `hide` do MLT (`audio`, `video` ou `both`). |
| Ganho de áudio da faixa | Aproximado | Compatível | Filtros constantes de `volume` / `gain` da faixa são mapeados diretamente de e para o ganho da faixa de áudio do Shrimply. |
| Lacunas, posições dos clipes, cortes de entrada/saída e durações de origem | Compatível | Compatível | Posições, lacunas `<blank>` e aparos inclusivos `in`/`out` do MLT seguem a taxa de quadros do projeto. |
| Ambas as pistas de uma mesma faixa do Kdenlive | Aproximado | Não exportado | Na importação, cada pista não vazia torna-se sua própria faixa e mixagens entre pistas são descartadas. |
| Sequências aninhadas | Aproximado | Aproximado | Sequências aninhadas usadas tornam-se sequências recolhidas na importação e sequências `<tractor>` aninhadas em `main_bin` na exportação. |
| Mixagens, crossfades, wipes e composições | Não importado | Não exportado | Mixagens e composições em nível de faixa são omitidas; fades de borda de clipe são compatíveis (veja Efeitos de vídeo/áudio abaixo). |
| Guias da linha do tempo e marcadores de clipe | Aproximado | Aproximado | Guias da sequência e cores de categoria são mapeados de e para comentários da linha do tempo; marcadores de clipe são anexados via `kdenlive:markers`. Guias pontuais usam um quadro na importação. |
| Grupos de clipes, zonas, notas, pastas do compartimento, miniaturas e clipes não utilizados do compartimento | Não importado | Não exportado | Descartados. |

## Mídia e geradores

| Origem no Kdenlive | Importar | Exportar | Notas |
| --- | --- | --- | --- |
| Arquivos de vídeo e áudio | Compatível | Compatível | Preserva o fluxo de vídeo/áudio selecionado (`vstream`/`astream`) e o estado desativado do clipe. |
| JPEG, PNG, WebP, BMP, TIFF, GIF, SVG e PDF | Compatível | Compatível | Importados como imagens (primeira página para PDF); exportados como produtores `avformat` locais. |
| Imagens em camadas do Krita e PSD | Compatível | Compatível | As camadas são importadas com redimensionamento por vizinho mais próximo. |
| Velocidade constante, reprodução reversa e preservação de tom | Compatível | Compatível | Transferidos via `timewarp` do MLT (`warp_speed`, `warp_resource`, `warp_pitch`). Quadros congelados são exportados com o filtro `freeze` do MLT. |
| Velocidade variável (remapeamento de tempo) | Não importado | Não exportado | Rampas de velocidade são omitidas; use `.fcpxml` para rampas de velocidade. |
| Dimensões de origem, seleção de fluxo e rotação da mídia | Compatível | Compatível | Seleção de fluxo é transferida em ambas as direções; rotação EXIF/do contêiner é lida na importação. |
| Proxies | Aproximado | Não exportado | A importação sempre usa o caminho do arquivo original e ignora proxies. |
| Cor sólida | Compatível | Compatível | Transferida via produtor `color` do MLT incluindo alfa. |
| Barras de cor | Aproximado | Aproximado | Mapeado entre `frei0r.test_pat_B` e o Padrão de Teste do Shrimply. |
| Ruído branco | Aproximado | Aproximado | Mapeado entre `noise` do MLT e o gerador de Ruído Branco do Shrimply. |
| Contador, incluindo seu bipe | Aproximado | Não exportado | Importado como texto animado mais clipes senoidais de 1 kHz com duração de um quadro. |
| Clipes de título (`kdenlivetitle`) | Não importado | Aproximado | A exportação grava clipes de texto do Shrimply como XML `kdenlivetitle` (`QGraphicsTextItem`) com fonte, tamanho, cor, negrito/itálico e alinhamento. |
| Sequências de imagens, apresentações de slides e marcadores de mídia ausente | Não importado | Não exportado | Caminhos de mídia ausente são preservados para revinculação na importação. |

Clipes de barras de cor, ruído branco e contador em projetos do Kdenlive
geralmente são armazenados em arquivos `.mlt` separados ao lado do projeto;
esses arquivos precisam estar legíveis durante a importação.

## Efeitos de vídeo

Na importação, apenas efeitos ativados em um clipe da linha do tempo são
importados (efeitos no clipe do compartimento, na faixa ou na sequência são
ignorados).

| Efeito do Kdenlive | Importar | Exportar | Notas |
| --- | --- | --- | --- |
| Transformar (`qtblend`) | Aproximado | Aproximado | Posição, escala, rotação, opacidade e quadros-chave são transferidos em ambas as direções (incluindo escala não uniforme). Transformações empilhadas são combinadas na importação. |
| Modos de mesclagem (`qtblend`) | Compatível | Compatível | Normal, Add, Multiply, Screen, Overlay, Darken, Lighten, Color Dodge, Color Burn, Hard Light, Soft Light, Difference e Exclusion são mapeados nativamente. Modos não reconhecidos tornam-se Normal. |
| Recortar (`qtcrop`) | Aproximado | Aproximado | Recorte retangular animado é transferido em ambas as direções. Preenchimento arredondado, circular ou colorido torna-se um retângulo simples na importação. |
| Desfoque gaussiano, de caixa e direcional | Aproximado | Aproximado | `avfilter.gblur` preserva planos RGB/Alfa/RGBA e quadros-chave; `avfilter.dblur` preserva raio e ângulo; desfoque de caixa é aproximado com desfoque gaussiano na importação. |
| Chroma key e luma key | Aproximado | Aproximado | `chroma` (cor-chave, similaridade) e `frei0r.lumakey` (limiar, suavidade, inverter) são transferidos com quadros-chave. |
| Lift / gamma / ganho e balanço de branco | Compatível | Compatível | `lift_gamma_gain` por canal RGB e temperatura Kelvin `frei0r.colgate` são mapeados de e para a Gradação de Cor do Shrimply com quadros-chave. |
| Saturação, deslocamento de matiz, brilho, contraste e `avfilter.eq` | Compatível | Compatível | Mapeado de e para a Correção de Cor com quadros-chave (`avfilter.eq`, `frei0r.hueshift0r`, `brightness`). |
| LUT 3D (`avfilter.lut3d`) | Compatível | Compatível | Transfere diretamente o caminho do arquivo LUT. |
| Inverter, espelhar / virar, pixelar, vinheta, nitidez, duotone, posterizar, limiar, brilho (glow), relevo, detecção de bordas, caleidoscópio, distorção de lente, aberração cromática, glitch, ruído / grão, pontilhamento (dithering) | Aproximado | Aproximado | Mapeados de e para os efeitos MLT/`frei0r`/`avfilter` correspondentes com parâmetros animados quando compatível. |
| Fade de ou para preto | Compatível | Compatível | Mapeado de e para fades de entrada e saída do clipe (`fade_from_black`, `fade_to_black`). |
| Correção seletiva de cor, desfoque radial/zoom, sombra projetada e outros efeitos de vídeo | Não importado | Não exportado | Omitidos. |

## Máscaras de efeito

| Máscara do Kdenlive | Importar | Exportar | Notas |
| --- | --- | --- | --- |
| Formas alfa retangulares e elípticas (`mask_start-frei0r.alphaspot`) | Aproximado | Aproximado | Transfere posição, tamanho, rotação, difusão (feather), inversão e quadros-chave para todos os modificadores de vídeo raster compatíveis listados acima. |
| Outras formas de máscara, modos, grupos aninhados ou grupos com efeitos não compatíveis | Não importado | Não exportado | Omitidos. |

## Efeitos de áudio

| Recurso de áudio do Kdenlive | Importar | Exportar | Notas |
| --- | --- | --- | --- |
| Fade in e fade out de clipe | Compatível | Compatível | Mapeado de e para fades de áudio do clipe (`fadein`, `fadeout`). |
| Ganho constante e volume animado | Compatível | Compatível | Mapeado de e para modificador de Ganho (Gain) em decibéis (`volume`) com quadros-chave. |
| Volume / ganho da faixa | Aproximado | Compatível | Ganho constante da faixa é mapeado de e para `<filter mlt_service="volume">` da faixa. |
| Pan / balanço, filtro passa-baixa / passa-alta, deslocamento de tom, equalizador de 3 bandas, compressor, limitador, noise gate, eco, chorus, tremolo, normalização de volume (loudness) | Aproximado | Aproximado | Mapeados de e para `panner`, `avfilter.lowpass`, `avfilter.highpass`, `rbpitch`, `ladspa.1197`, `avfilter.acompressor`, `avfilter.alimiter`, `avfilter.agate`, `avfilter.aecho`, `avfilter.chorus`, `avfilter.tremolo` e `loudness` com quadros-chave. |
| Reverb, distorção e todos os outros efeitos de áudio | Não importado | Não exportado | Omitidos. |

## Legendas

| Recurso de legendas do Kdenlive | Importar | Exportar | Notas |
| --- | --- | --- | --- |
| Legendas na sequência ativa (ASS) | Aproximado | Não exportado | Na importação, temporização, texto, quebras de linha e espaços rígidos são importados com estilo padrão centralizado na parte inferior; faixas ocultas permanecem desativadas. Para exportar, salve legendas ASS independentes via [Exportar](../export.md#captions-and-plain-text). |
| Legendas em sequências aninhadas e outros formatos de legenda | Não importado | Não exportado | Omitidos. |

## Quando a importação para

A importação não grava nada se a estrutura do projeto for inválida ou se um
efeito compatível ou um arquivo anexado necessário estiver malformado. Isso inclui
um arquivo de projeto corrompido, taxa de quadros ou linha do tempo ausente,
valores inválidos em um efeito compatível e um PDF, imagem em camadas, arquivo
de legenda ou arquivo de gerador ilegível.
