# Adobe Premiere Pro

Abra um projeto do Premiere Pro (`.prproj`) ou uma exportação XML legada do
Final Cut Pro 7 (`.xml`, raiz `xmeml`). Para XML, selecione uma sequência no
Premiere Pro e escolha **Arquivo → Exportar → XML do Final Cut Pro** (consulte o
[guia de exportação XML da Adobe](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html)).
Exportações `xmeml` legadas de outros editores, incluindo o DaVinci Resolve,
seguem as mesmas regras de conversão. Consulte [Importar](../import.md#media-handling-on-import)
para saber como arquivos MKV e WebM são tratados.

Apenas as linhas **Compatível** e **Aproximado** abaixo são convertidas; todo o
restante é omitido.

| Recurso do Premiere Pro | Status | O que você obtém |
| --- | --- | --- |
| Seleção de sequência | Aproximado | Apenas a primeira sequência do arquivo é importada. Exporte uma única sequência para XML para escolher outra. |
| Nome do projeto, taxa de quadros e tamanho da tela | Compatível | Obtidos a partir da sequência. Usa o tamanho de tela padrão do Shrimply caso as dimensões estejam ausentes. |
| Faixas de vídeo e áudio | Compatível | A ordem das faixas e o estado ativado/silenciado são preservados. |
| Faixas estéreo separadas (`.xml`) | Compatível | Faixas de canais estéreo pareadas exportadas pelo Premiere são reagrupadas em uma única faixa. |
| Clipes, cortes, lacunas, aparos e ativação de clipes | Compatível | Clipes de vídeo, imagem e áudio baseados em arquivo mantêm o intervalo na linha do tempo, aparos de origem, duração e estado ativado/silenciado. |
| Clipes sobrepostos | Aproximado | Movidos para faixas adjacentes. |
| Caminhos de mídia locais | Compatível | Resolvidos a partir do projeto ou XML. Arquivos `.prproj` nativos também recorrem aos caminhos relativos armazenados quando o projeto e a mídia são movidos juntos. Arquivos offline mantêm seus caminhos para revinculação. |
| Velocidade de reprodução constante para a frente | Aproximado | Preservada em `.prproj` nativos; omitida em `.xml`. |
| Transições | Não importado | Tornam-se cortes secos. O `.xml` recupera as posições de corte ao redor das transições a partir do alinhamento da transição. |
| Velocidade reversa, quadros congelados e remapeamento de tempo | Não importado | Omitido. |
| Faixas de dados e legendas | Não importado | Omitido. |
| Sequências aninhadas e clipes multicâmera | Não importado | Omitido. |
| Geradores, títulos e gráficos | Não importado | Omitido. |
| Efeitos, quadros-chave, marcadores e roteamento do mixer | Não importado | Omitido. |
