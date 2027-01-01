# DaVinci Resolve

O Shrimply importa projetos nativos do DaVinci Resolve (`.drp`, exportados pelo
Gerenciador de Projetos) e linhas do tempo (`.drt`, exportadas a partir da linha
do tempo selecionada). Para maior fidelidade em efeitos, marcadores e velocidade
— ou para exportar edições de volta para o DaVinci Resolve — use
[OpenTimelineIO](otio.md) (`.otio`),
[Final Cut Pro XML](final-cut-pro.md) (`.fcpxml`),
[Final Cut Pro 7 XML](premiere.md) (`.xml`) ou
[CMX 3600 EDL](edl.md) (`.edl`). Consulte
[Intercâmbio de linha do tempo](../interchange.md#media-handling) para saber
como caminhos de mídia, MKV e WebM são tratados.

## Importação (`.drp` / `.drt`)

Apenas as linhas **Suportado** e **Aproximado** abaixo são convertidas; todo o
restante é omitido.

| Recurso do DaVinci Resolve | Status | O que você obtém |
| --- | --- | --- |
| Seleção de linha do tempo | Aproximado | Usa a linha do tempo ativa quando identificada, ou a primeira linha do tempo caso contrário. Exporte arquivos `.drt` individuais para importar outras linhas do tempo. |
| Nome do projeto, taxa de quadros e tamanho da tela | Suportado | Obtidos da linha do tempo (o nome do projeto recorre ao nome do projeto do Resolve). |
| Faixas de vídeo e áudio | Suportado | Importadas em ordem. |
| Sinalizadores de faixa (visibilidade, mudo, bloqueio, roteamento) | Não importado | Omitido. |
| Clipes, posições de corte, lacunas, aparas e ativação de clipes | Suportado | Posições relativas ao início da linha do tempo, aparas de origem, índice de fluxo, taxa de quadros da mídia e estado ativado do clipe são preservados. |
| Clipes sobrepostos | Aproximado | Movidos para faixas adjacentes. |
| Referências de mídia baseadas em arquivo | Suportado | Caminhos locais são resolvidos e arquivos offline mantêm seus caminhos para revinculação. Clipes sem uma origem baseada em arquivo são ignorados. |
| Clipes compostos e linhas do tempo aninhadas | Aproximado | Tornam-se sequências dobradas. Linhas do tempo aninhadas com uma taxa de quadros ou tamanho de tela diferente são conformadas ao projeto que as contém; clipes mais curtos que um quadro de saída após a conformação são ignorados. |
| Transições (`Sm2TiTransition`) | Aproximado | Transições de vídeo e áudio entre clipes contíguos tornam-se transições de corte correspondentes do Shrimply; transições de borda tornam-se fades de entrada ou saída. |
| Legendas (`SubtitleTrackVec`) | Aproximado | Itens de legenda em texto simples são importados como legendas do Shrimply com estilo padrão; itens de legenda ilegíveis são ignorados. |
| Retemporização e alterações de velocidade | Não importado | Omitido; os clipes são reproduzidos na velocidade normal. Exporte `.otio` ou `.fcpxml` do Resolve para transferir alterações de velocidade. |
| Efeitos, títulos e composições do Fusion e gradações de cor | Não importado | Omitido. |
| Marcadores de clipe | Não importado | Omitido. Exporte `.otio`, `.fcpxml` ou `.xml` do Resolve para transferir marcadores. |
| Efeitos de áudio e roteamento do Fairlight | Não importado | Omitido. |

## Exportação para o DaVinci Resolve

O Shrimply não grava bancos de dados `.drp` ou `.drt` nativos. Para enviar uma
linha do tempo do Shrimply para o DaVinci Resolve, exporte um dos formatos de
intercâmbio compatíveis com o Resolve em **Exportar → Tipo de arquivo**:

- **[Final Cut Pro XML](final-cut-pro.md)** (`.fcpxml`) — Melhor fidelidade
  geral para quadros-chave, transformação, recorte, modos de mesclagem,
  retemporização, títulos, legendas e efeitos comuns.
- **[Final Cut Pro 7 XML](premiere.md)** (`.xml`) — Boa alternativa para linhas
  do tempo de taxa inteira ou NTSC com grupos A/V vinculados e quadros-chave.
- **[OpenTimelineIO](otio.md)** (`.otio`) — Estrutura de edição limpa,
  sequências dobradas, velocidade constante e marcadores.
- **[CMX 3600 EDL](edl.md)** (`.edl`) — Cortes, dissoluções e marcadores em
  faixa única para fluxos tradicionais de conformação.
