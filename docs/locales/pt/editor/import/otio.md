# OpenTimelineIO

Abra uma linha do tempo `.otio` simples (`Timeline.1` / `Stack.1`) e escolha o
tamanho da tela e a taxa de quadros na caixa de diálogo de importação. Use as
configurações da sequência original para obter a temporização mais fiel.
Consulte [Importar](../import.md#media-handling-on-import) para saber como
arquivos MKV e WebM são tratados.

Apenas as linhas **Compatível** e **Aproximado** abaixo são convertidas; todo
o restante é omitido.

| Recurso do OTIO | Status | O que você obtém |
| --- | --- | --- |
| Nome do projeto | Compatível | Obtido a partir do nome da linha do tempo, recorrendo ao nome do arquivo `.otio` caso ausente. |
| Tamanho da tela e taxa de quadros | Não importado | Escolhidos na caixa de diálogo de importação (o esquema principal do OTIO não os armazena). |
| Faixas de vídeo e áudio | Compatível | A ordem das faixas e o estado de ativação são preservados. Tipos de faixa não compatíveis são ignorados. |
| Clipes e lacunas (`Clip.1`, `Clip.2`, `Gap.1`, `Filler.1`) | Compatível | As posições de corte acumulam os tempos de origem e arredondam para a grade de quadros de saída. Clipes mais curtos que um quadro são ignorados; uma lacuna no final pode não estender a linha do tempo. |
| Cortes de origem e timecode da mídia | Compatível | Usa `source_range`, ou `available_range` se omitido, subtraindo o timecode inicial de `available_range`. |
| Mídia local (`ExternalReference.1`) | Compatível | Suporta caminhos absolutos, caminhos relativos ao arquivo `.otio` e URLs `file:`. Usa a referência de mídia ativa quando existem várias. Arquivos locais offline mantêm seus caminhos para revinculação. |
| Pilhas e faixas aninhadas | Aproximado | Tornam-se sequências recolhidas editáveis com cortes aplicados. Reproduz apenas o tipo de mídia correspondente à faixa pai. |
| Dissoluções SMPTE (`Transition.1`) | Aproximado | Tornam-se crossfades centralizados entre clipes adjacentes ou fades de entrada/saída nas bordas do clipe. Deslocamentos assimétricos são aproximados e as durações podem ser limitadas aos clipes adjacentes. |
| Reprodução em velocidade constante (`LinearTimeWarp.1`) | Aproximado | Deformações temporais lineares diferentes de zero ativadas em clipes baseados em arquivo alteram a velocidade de reprodução mantendo a duração da edição. Se houver várias em um clipe, apenas a última é aplicada. |
| Cor sólida do Kdenlive (`GeneratorReference.1`) | Compatível | `kdenlive:SolidColor` em uma faixa de vídeo torna-se um fundo sólido do Shrimply. |
| Clipes desativados | Não importado | Preservados como lacunas. |
| Mídia ausente, URLs remotas, sequências de imagens e outros geradores | Não importado | Preservados como lacunas. |
| Quadros congelados (velocidade zero), rampas de velocidade e outros efeitos | Não importado | Omitidos. |
| Transições que não são dissoluções | Não importado | Tornam-se cortes secos. |
| Marcadores e timecode inicial da linha do tempo | Não importado | Omitidos. |
| Pacotes OTIO (`.otioz`, `.otiod`) | Não importado | Não aceitos; exporte uma linha do tempo `.otio` simples com arquivos de mídia separados. |
