# Final Cut Pro

Abra uma exportação XML do Final Cut Pro (`.fcpxml`) ou um pacote
(`.fcpxmld`). Se o seletor de arquivos abrir `.fcpxmld` como uma pasta,
selecione `Info.fcpxml` dentro dela. No Final Cut Pro, ative a linha do tempo
e escolha **Arquivo → Exportar XML**. Para Final Cut Pro 7 XML legado (`.xml`,
raiz `xmeml`), consulte [Adobe Premiere Pro](premiere.md). Consulte
[Importar](../import.md#media-handling-on-import) para obter detalhes sobre o
tratamento de MKV e WebM.

Apenas as linhas **Suportado** e **Aproximado** abaixo são convertidas; todo o
restante é omitido.

| Recurso do Final Cut Pro | Status | O que você obtém |
| --- | --- | --- |
| Seleção de projeto | Aproximado | Apenas a linha do tempo do primeiro projeto na exportação é importada. Exporte um projeto por vez para projetos separados no Shrimply. |
| Nome do projeto, tamanho da tela e taxa de quadros | Suportado | O nome do projeto vem do elemento do projeto (recorrendo ao nome do arquivo quando ausente); o tamanho da tela e a taxa de quadros vêm do formato da sequência (ou do nome de formato predefinido), recorrendo aos padrões do Shrimply quando ausentes. |
| Storylines, clipes conectados e lacunas | Suportado | Storyline principal, storylines secundárias, trilhas conectadas e lacunas começando do zero a partir de `tcStart`. Edições de subquadro são ajustadas à grade de quadros; edições mais curtas que um quadro são ignoradas. |
| Clipes de vídeo, imagem estática e áudio | Suportado | Clipes baseados em arquivo mantêm aparas, edições de áudio divididas, seleção de fluxo, estado ativado e agrupamento de vídeo/áudio. Faixas de áudio separam-se por trilha e função. |
| Referências de mídia e proxies | Suportado | Resolve URLs `file:` e caminhos relativos à pasta do XML. Dá preferência à mídia original e recorre a proxies quando nenhum caminho original está presente. Arquivos locais offline mantêm seus caminhos para revinculação. |
| Clipes compostos e sincronizados | Aproximado | Achatados para clipes editáveis na linha do tempo. Ajustes visuais no nível do contêiner são omitidos. |
| Clipes multicâmera | Aproximado | Achatados para os ângulos explicitamente selecionados. Clipes sem uma seleção explícita de ângulo são ignorados. |
| Audições | Aproximado | Apenas o clipe ativo é importado. |
| Conformidade espacial e transformação | Aproximado | Ajuste estático (fit), preenchimento (fill), nenhum (none), escala, posição, âncora e rotação em clipes de mídia. Animações com quadros-chave são reduzidas a valores estáticos; ajustes em contêineres ou títulos são omitidos. |
| Opacidade e modos de mesclagem | Aproximado | A opacidade estática em clipes de mídia é mantida; todos os modos de mesclagem tornam-se Normal. |
| Volume do clipe e canais de áudio | Aproximado | O volume estático em dB (incluindo ganho do contêiner) é mantido; o áudio é silenciado quando todos os canais ou funções estão desativados. O volume animado é reduzido a valores estáticos. |
| Legendas e títulos | Aproximado | A temporização e o texto editável são mantidos usando o estilo padrão do Shrimply (legendas agrupadas por função; títulos como clipes de texto). Títulos sem texto são ignorados. |
| Marcadores e marcadores de capítulo | Aproximado | Tornam-se comentários com seu texto e duração (pelo menos um quadro). |
| Transições | Não importado | Tornam-se cortes secos. |
| Retemporização (`timeMap`, `conform-rate`) | Não importado | Omitida. |
| Efeitos, máscaras, correções de cor, geradores e modelos do Motion | Não importado | Omitidos. |
