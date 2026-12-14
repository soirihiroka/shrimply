# DaVinci Resolve

Abra um projeto do DaVinci Resolve (`.drp`, exportado pelo Gerenciador de
Projetos) ou uma linha do tempo (`.drt`, exportada a partir da linha do tempo
selecionada). Para exportações alternativas de linha do tempo do Resolve, o
Shrimply também aceita [OpenTimelineIO](otio.md) (`.otio`),
[Final Cut Pro XML](final-cut-pro.md) (`.fcpxml`) e
[Final Cut Pro 7 XML legado](premiere.md) (`.xml`). Consulte
[Importar](../import.md#media-handling-on-import) para obter detalhes sobre o
tratamento de MKV e WebM.

Apenas as linhas **Suportado** e **Aproximado** abaixo são convertidas; todo o
restante é omitido.

| Recurso do DaVinci Resolve | Status | O que você obtém |
| --- | --- | --- |
| Seleção de linha do tempo | Aproximado | Usa a linha do tempo ativa quando identificada, ou a primeira linha do tempo caso contrário. Exporte arquivos `.drt` individuais para importar outras linhas do tempo. |
| Nome do projeto, taxa de quadros e tamanho da tela | Suportado | Obtidos da linha do tempo (o nome do projeto recorre ao nome do projeto do Resolve). |
| Faixas de vídeo e áudio | Suportado | Importadas em ordem. |
| Sinalizadores de faixa (visibilidade, mudo, bloqueio, roteamento) | Não importado | Omitido. |
| Clipes, posições de corte, lacunas e aparas de origem | Suportado | Posições relativas ao início da linha do tempo, aparas de origem, índice de fluxo e taxa de quadros da mídia são preservados. |
| Clipes sobrepostos | Aproximado | Movidos para faixas adjacentes. |
| Referências de mídia baseadas em arquivo | Suportado | Caminhos locais são resolvidos e arquivos offline mantêm seus caminhos para revinculação. Clipes sem uma origem baseada em arquivo são ignorados. |
| Clipes compostos e linhas do tempo aninhadas | Aproximado | Tornam-se sequências dobradas. Linhas do tempo aninhadas com uma taxa de quadros ou tamanho de tela diferente são conformadas ao projeto que as contém; clipes mais curtos que um quadro de saída após a conformação são ignorados. |
| Retemporização e alterações de velocidade | Não importado | Omitido; os clipes são reproduzidos na velocidade normal. |
| Transições e itens da linha do tempo que não são clipes | Não importado | Omitido. |
| Efeitos, títulos e composições do Fusion e gradações de cor | Não importado | Omitido. |
| Legendas | Não importado | Omitido. |
| Marcadores de clipe | Não importado | Omitido. |
| Efeitos de áudio e roteamento do Fairlight | Não importado | Omitido. |
