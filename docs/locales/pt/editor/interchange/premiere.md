# Adobe Premiere Pro

O Shrimply importa projetos nativos do Premiere Pro (`.prproj`) e arquivos XML
legados do Final Cut Pro 7 (`.xml`, raiz `xmeml`), e exporta FCP7 XML (`.xml`)
para o Premiere Pro. No Premiere Pro, escolha **Arquivo → Exportar → XML do
Final Cut Pro** para exportar uma sequência (consulte o
[guia de exportação XML da Adobe](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html)).
Arquivos `xmeml` legados de outros editores, incluindo o DaVinci Resolve, seguem
as mesmas regras. Consulte [Intercâmbio de linha do tempo](../interchange.md#media-handling)
para saber como caminhos de mídia, MKV e WebM são tratados.

## Importação

Apenas as linhas **Compatível** e **Aproximado** abaixo são convertidas; todo o
restante é omitido.

| Recurso do Premiere Pro | Status | O que você obtém |
| --- | --- | --- |
| Seleção de sequência | Aproximado | Apenas a primeira sequência do arquivo é importada. Exporte uma única sequência para XML para escolher outra. |
| Nome do projeto, taxa de quadros e tamanho da tela | Compatível | Obtidos a partir da sequência. Usa o tamanho de tela padrão do Shrimply caso as dimensões estejam ausentes. |
| Faixas de vídeo e áudio | Compatível | A ordem das faixas e o estado ativado/silenciado são preservados. |
| Faixas estéreo separadas (`.xml`) | Compatível | Faixas de canais estéreo pareadas exportadas pelo Premiere são reagrupadas em uma única faixa. |
| Clipes, cortes, lacunas, aparos, índice de fluxo e ativação de clipes | Compatível | Clipes de vídeo, imagem e áudio baseados em arquivo mantêm o intervalo na linha do tempo, aparos de origem, duração, índice de fluxo (`.xml`), grupos de A/V vinculados (`.xml`) e estado ativado/silenciado. |
| Clipes sobrepostos | Aproximado | Movidos para faixas adjacentes. |
| Caminhos de mídia locais | Compatível | Resolvidos a partir do projeto ou XML. Arquivos `.prproj` nativos também recorrem aos caminhos relativos armazenados quando o projeto e a mídia são movidos juntos. Arquivos offline mantêm seus caminhos para revinculação. |
| Velocidade constante, reverso e congelamento | Aproximado | Velocidade para a frente, reprodução reversa e quadros congelados são importados tanto em `.prproj` quanto em `.xml` (`Time Remap`). Rampas de velocidade variável são omitidas. |
| Transições | Aproximado | Transições de corte (Cross Fade, Fade Through Color, Wipe, Iris, Clock Wipe, Slide, Push, Zoom, Spin, Flip, crossfades de áudio) e fades de borda são aproximados tanto em `.prproj` quanto em `.xml`. |
| Transformação, recorte, opacidade e modos de mesclagem (`.xml`) | Aproximado | Basic Motion (posição, escala, rotação, âncora), Crop, Opacidade (incluindo quadros-chave) e modos de mesclagem `<compositeMode>` são importados de `.xml`. Omitidos em `.prproj`. |
| Níveis de áudio, pan e filtros comuns (`.xml`) | Aproximado | Níveis de áudio, Pan de áudio (incluindo quadros-chave) e filtros reconhecidos de vídeo/áudio são aproximados a partir de `.xml`. Omitidos em `.prproj`. |
| Sequências aninhadas, color mattes, barras e títulos de texto (`.xml`) | Aproximado | Itens `<sequence>` aninhados tornam-se sequências dobradas; geradores Color Matte, Bars e Text tornam-se fundos ou clipes de texto editáveis em `.xml`. Omitidos em `.prproj`. |
| Marcadores de sequência e de clipe (`.xml`) | Aproximado | Marcadores de sequência tornam-se comentários com cores correspondentes; marcadores de clipe são anexados aos clipes em `.xml`. Omitidos em `.prproj`. |
| Clipes multicâmera, faixas de dados, legendas e roteamento do mixer | Não importado | Omitido. |

## Exportação

Escolha **Final Cut Pro 7 XML (`.xml`)** em **Exportar → Tipo de arquivo**.
Exige uma taxa de quadros inteira ou NTSC.

| Recurso do Shrimply | Status | O que o Premiere Pro recebe |
| --- | --- | --- |
| Configurações da sequência, faixas, cortes, aparos e índice de fluxo | Compatível | Tamanho da tela, taxa, faixas de vídeo/áudio, ativação de faixa e clipe, grupos A/V vinculados (`<link>`) e índice de fluxo `<sourcetrack>`. |
| Velocidade constante, reverso e congelamento | Compatível | Exportados como `Time Remap` (porcentagem `speed` e sinalizador `reverse`). Rampas de velocidade variável são omitidas. |
| Transições de corte e fades de borda | Aproximado | Transições de corte entre clipes contíguos e fades de entrada/saída de clipe são exportados como elementos `<transitionitem>`. |
| Transformação, recorte, opacidade e modos de mesclagem | Aproximado | Basic Motion (escala, rotação, centro, ponto de âncora), Crop e Opacidade são exportados com quadros-chave; modos de mesclagem são exportados via `<compositeMode>`. |
| Modificadores visuais e de áudio | Aproximado | Modificadores de vídeo reconhecidos (desfoque, nitidez, vinheta, inverter, brilho/glow, chroma/luma key, correção/gradação de cor, LUT, espelho, pixelar, posterizar, limiar, relevo, detecção de bordas, distorção de lente, grão de filme, sombra projetada) e modificadores de áudio (filtro passa-baixa/passa-alta, tom, equalizador, compressor, limitador, noise gate, eco, chorus, tremolo, reverb, distorção, loudness) são exportados como nós `<filter>` com parâmetros em quadros-chave. |
| Ganho de áudio e pan | Aproximado | Ganho combinado do clipe e da faixa é exportado como Audio Levels (com quadros-chave); pan é exportado como Audio Pan (com quadros-chave). |
| Geradores e clipes de texto | Aproximado | Clipes de Cor Sólida, Padrão de Teste, Ruído Branco e Texto são exportados como elementos `<generatoritem>`. |
| Sequências dobradas | Aproximado | Exportadas como itens `<sequence>` aninhados dentro de `<clipitem>`. |
| Comentários da linha do tempo e marcadores de clipe | Aproximado | Exportados como elementos `<marker>` de sequência e de clipe com cores correspondentes. |
| Legendas e máscaras de efeito | Não exportado | Omitidos; exporte legendas separadamente via [Exportar](../export.md#captions-and-plain-text). |
