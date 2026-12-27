# VEGAS Pro

O Shrimply importa projetos do Sony e MAGIX VEGAS Pro (`.veg`) junto com suas
mídias de origem. Se você moveu o projeto do Windows, mantenha os arquivos de
mídia nas mesmas pastas relativas ao arquivo `.veg`. Consulte
[Intercâmbio de linha do tempo](../interchange.md#media-handling) para saber
como caminhos de mídia, MKV e WebM são tratados.

## Importação

Apenas as linhas **Compatível** e **Aproximado** abaixo são convertidas; todo o
restante é omitido. O projeto precisa conter pelo menos um evento compatível
baseado em arquivo para ser convertido.

| Recurso do VEGAS Pro | Status | O que você obtém |
| --- | --- | --- |
| Tamanho da tela e taxa de quadros | Compatível | Obtidos das configurações do projeto do VEGAS; os limites dos eventos se ajustam à grade de quadros do projeto. |
| Faixas de vídeo e áudio | Compatível | A ordem das faixas e o estado de silenciamento das faixas são preservados. |
| Eventos sobrepostos em uma faixa | Aproximado | Colocados em faixas adjacentes. |
| Eventos de vídeo, áudio e imagem estática baseados em arquivo | Compatível | Cortes, aparos, takes ativos e grupos de eventos são preservados; canais surround agrupados compartilham um único clipe de áudio. |
| Velocidade de reprodução e subclipes invertidos | Aproximado | Convertidos; confira os limites dos subclipes com alteração de tempo e invertidos em relação à linha do tempo original. |
| Opacidade de evento, ganho e fades de borda | Aproximado | Convertidos; confira os níveis e as curvas de fade em relação à mixagem original. |
| Marcadores e regiões | Aproximado | Tornam-se comentários na linha do tempo preservando texto e intervalo. |
| Títulos, mídia gerada e projetos `.veg` aninhados | Não importado | Ignorados; renderize-os como arquivos de mídia no VEGAS antes de converter. |
| Pan/crop, movimento de faixa, efeitos, loops, envelopes e roteamento do mixer | Não importado | Omitido; renderize no VEGAS os eventos carregados de efeitos antes de converter. |

## Exportação

O Shrimply não exporta projetos `.veg` nativos. Para levar uma linha do tempo
do Shrimply para o VEGAS Pro, exporte [Final Cut Pro 7 XML](premiere.md)
(`.xml`) ou [CMX 3600 EDL](edl.md) (`.edl`), ou renderize mídias intermediárias
via [Exportar](../export.md).
