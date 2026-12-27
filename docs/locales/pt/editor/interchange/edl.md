# CMX 3600 EDL

O Shrimply exporta Listas de Decisão de Edição CMX 3600 (`.edl`) para fluxos
tradicionais de conformação e cor. O Shrimply não importa arquivos `.edl`.
Consulte [Intercâmbio de linha do tempo](../interchange.md#media-handling) para
os requisitos de caminhos de mídia locais.

## Exportação

Escolha **CMX 3600 EDL (`.edl`)** em **Exportar → Tipo de arquivo**. Exige uma
única faixa de vídeo ativada com mídia local, até 999 eventos e uma taxa de
quadros de 23,976, 24, 25, 29,97 ou 30 fps (timecode non-drop abaixo de 24
horas).

| Recurso do Shrimply | Status | O que a EDL contém |
| --- | --- | --- |
| Faixa de vídeo única ativada | Compatível | Uma faixa de vídeo (`V`) com números de evento sequenciais (`001`–`999`). Múltiplas faixas ou faixas de áudio são rejeitadas — use `.xml`, `.fcpxml`, `.kdenlive` ou `.otio` em vez disso. |
| Cortes, lacunas e aparos de origem | Compatível | Timecodes de entrada/saída de origem e gravação além dos comentários de URL de arquivo `* FROM CLIP NAME:` e `* FROM CLIP:`. |
| Dissoluções de corte | Aproximado | Transições entre clipes contíguos são exportadas como códigos de edição de dissolução (`D`) com duração em quadros. |
| Velocidade constante para a frente | Aproximado | Velocidades constantes para a frente diferentes de 1× são exportadas como entradas de memória de movimento `M2`. Reverso, congelamento e rampas de velocidade variável são rejeitados. |
| Comentários da linha do tempo e marcadores de clipe | Aproximado | Exportados como comentários `* LOC:` com timecode, nome da cor e texto. |
| Faixas ou clipes desativados | Não exportado | Ignorados. |
| Faixas de áudio, fluxos alternativos, transformações, opacidade, efeitos, geradores, títulos, legendas e sequências dobradas | Não exportado | Omitidos (ou rejeitados para fluxos alternativos); use `.fcpxml`, `.xml`, `.kdenlive` ou `.otio` para linhas do tempo mais ricas. |
