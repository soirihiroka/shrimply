# OpenTimelineIO

O Shrimply importa e exporta linhas do tempo `.otio` simples (`Timeline.1` /
`Stack.1`). Na importação, escolha o tamanho da tela e a taxa de quadros na caixa
de diálogo de importação (use as configurações da sequência original para obter
a temporização mais fiel). Consulte
[Intercâmbio de linha do tempo](../interchange.md#media-handling) para saber
como caminhos de mídia, MKV e WebM são tratados.

Apenas as linhas **Compatível** e **Aproximado** são transferidas; todo o
restante é omitido.

| Recurso do OTIO | Importar | Exportar | Notas |
| --- | --- | --- | --- |
| Nome do projeto | Compatível | Compatível | Armazenado como o nome da linha do tempo (a importação recorre ao nome do arquivo `.otio`). |
| Tamanho da tela e taxa de quadros | Não importado | Aproximado | O OTIO principal não armazena o tamanho da tela; a exportação grava a taxa de quadros do projeto nos valores `RationalTime.1`, e a importação permite escolher tamanho da tela e taxa de quadros. |
| Faixas de vídeo e áudio | Compatível | Compatível | A ordem das faixas, o estado ativado e os metadados de ganho de faixa do Shrimply são transferidos em ambas as direções. |
| Clipes, clipes desativados e lacunas (`Clip.1`, `Clip.2`, `Gap.1`, `Filler.1`) | Compatível | Compatível | Cortes, aparos, estado desativado e lacunas são transferidos sem perda. A importação ajusta à grade de quadros de saída e ignora clipes mais curtos que um quadro. |
| Cortes de origem e timecode da mídia | Compatível | Compatível | Usa `source_range` e `available_range`. |
| Mídia local (`ExternalReference.1`) | Compatível | Compatível | Suporta caminhos absolutos, caminhos relativos e URLs `file:`. Arquivos locais offline mantêm seus caminhos para revinculação na importação. |
| Pilhas e faixas aninhadas | Aproximado | Aproximado | Sequências dobradas são transferidas como nós `Stack.1` aninhados com aparos aplicados. |
| Transições (`Transition.1`) | Aproximado | Aproximado | Dissoluções (`SMPTE_Dissolve`), transições nomeadas (`Custom_Transition`) e fades de borda são transferidos entre clipes contíguos ou bordas de clipe. |
| Velocidade constante, reverso e congelamento (`LinearTimeWarp.1`, `FreezeFrame.1`) | Aproximado | Compatível | Velocidade constante, reprodução reversa e quadros congelados são transferidos via efeitos de tempo padrão do OTIO. |
| Geradores (`GeneratorReference.1`) | Aproximado | Aproximado | Cor sólida (`kdenlive:SolidColor`), barras SMPTE (`SMPTEBars`), ruído branco (`WhiteNoise`) e texto do Shrimply (`shrimply:Text`) são transferidos em ambas as direções. |
| Marcadores de clipe e de linha do tempo (`Marker.2`) | Aproximado | Aproximado | Marcadores de clipe são anexados aos clipes; comentários da linha do tempo são transferidos como marcadores no nível da pilha com nomes de cores. |
| Metadados de clipe do Shrimply | Aproximado | Aproximado | Opacidade estática, modo de mesclagem, ganho, pan e índice de fluxo fazem ida e volta via `metadata.shrimply`. |
| Transformação, recorte, quadros-chave, efeitos visuais/áudio e legendas | Não importado | Não exportado | Omitidos; use [Final Cut Pro XML](final-cut-pro.md), [Kdenlive](kdenlive.md) ou [FCP7 XML](premiere.md) para efeitos e quadros-chave. |
| Pacotes OTIO (`.otioz`, `.otiod`) | Não importado | Não exportado | Apenas arquivos `.otio` simples com mídia local separada. |
