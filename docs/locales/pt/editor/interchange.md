# Intercâmbio de linha do tempo

O Shrimply importa arquivos de projeto e linha do tempo de outros editores de
vídeo e exporta linhas do tempo editáveis de volta sem decodificar nem
recodificar suas mídias.

- **Importar**: No desktop, escolha **Abrir projeto**, selecione um arquivo de
  projeto ou linha do tempo de outro editor e escolha onde salvar o projeto
  `.shrimplydb` convertido. Revise os avisos de conversão e confira a linha do
  tempo em relação à edição original antes de continuar.
- **Exportar**: Clique em **Exportar** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) e
  escolha um formato de linha do tempo em **Exportar → Tipo de arquivo** para
  continuar editando em outro aplicativo. Para arquivos renderizados de vídeo,
  áudio ou legendas, consulte [Exportar](export.md).

## Editores e formatos compatíveis

Abra qualquer página de editor ou formato para ver tabelas detalhadas de
importação e exportação, regras exatas de conversão e ressalvas.

| Editor ou formato | Importar | Exportar |
| --- | --- | --- |
| [Adobe Premiere Pro](interchange/premiere.md) | `.prproj`, FCP7 XML (`.xml`) | FCP7 XML (`.xml`) |
| [Final Cut Pro](interchange/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), FCP7 XML (`.xml`) | `.fcpxml`, FCP7 XML (`.xml`) |
| [DaVinci Resolve](interchange/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` | `.otio`, `.fcpxml`, `.xml`, `.edl` |
| [Kdenlive](interchange/kdenlive.md) | `.kdenlive` | `.kdenlive`, `.otio` |
| [VEGAS Pro](interchange/vegas.md) | `.veg` | Nenhum |
| [OpenTimelineIO](interchange/otio.md) | `.otio` | `.otio` |
| [CMX 3600 EDL](interchange/edl.md) | Nenhum | `.edl` |

Se o seletor de arquivos abrir um pacote `.fcpxmld` como uma pasta, selecione
`Info.fcpxml` dentro dele.

## Matriz de recursos de importação

| Recurso | Premiere (`.prproj`) | FCP7 XML (`.xml`) | Final Cut Pro (`.fcpxml`) | Resolve (`.drp` / `.drt`) | VEGAS (`.veg`) | Kdenlive (`.kdenlive`) | OTIO (`.otio`) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Faixas, cortes, lacunas, aparos | Compatível | Compatível | Compatível | Compatível | Compatível | Compatível | Compatível |
| Ativação de faixa / clipe | Compatível | Compatível | Compatível | Aproximado | Compatível | Compatível | Compatível |
| Fluxos de mídia alternativos | Não importado | Compatível | Compatível | Compatível | Aproximado | Compatível | Aproximado |
| Velocidade, reverso, congelamento | Aproximado | Aproximado | Aproximado | Não importado | Aproximado | Compatível | Aproximado |
| Transições de corte e fades | Aproximado | Aproximado | Aproximado | Aproximado | Aproximado | Aproximado | Aproximado |
| Transformação e recorte (com quadros-chave) | Não importado | Aproximado | Aproximado | Não importado | Não importado | Aproximado | Não importado |
| Opacidade e modos de mesclagem | Não importado | Compatível | Compatível | Não importado | Aproximado | Compatível | Aproximado |
| Efeitos visuais e cor | Não importado | Aproximado | Aproximado | Não importado | Não importado | Aproximado | Não importado |
| Ganho de áudio, pan e efeitos | Não importado | Aproximado | Aproximado | Não importado | Aproximado | Aproximado | Aproximado |
| Títulos e geradores | Não importado | Aproximado | Aproximado | Não importado | Não importado | Aproximado | Não importado |
| Legendas | Não importado | Não importado | Aproximado | Aproximado | Não importado | Aproximado | Não importado |
| Sequências aninhadas / dobradas | Não importado | Aproximado | Aproximado | Aproximado | Não importado | Aproximado | Aproximado |
| Marcadores e comentários | Não importado | Aproximado | Aproximado | Não importado | Aproximado | Aproximado | Aproximado |

## Matriz de recursos de exportação

| Recurso | FCP7 XML (`.xml`) | Final Cut Pro (`.fcpxml`) | Kdenlive (`.kdenlive`) | OpenTimelineIO (`.otio`) | CMX 3600 EDL (`.edl`) |
| --- | --- | --- | --- | --- | --- |
| Faixas, cortes, lacunas, aparos | Compatível | Compatível | Compatível | Compatível | Apenas uma faixa de vídeo |
| Ativação de faixa / clipe | Compatível | Compatível | Compatível | Compatível | Apenas clipes ativados |
| Fluxos de mídia alternativos | Compatível | Compatível | Compatível | Aproximado | Não exportado |
| Velocidade, reverso, congelamento | Compatível | Compatível | Compatível | Compatível | Velocidade para a frente (`M2`) |
| Rampas de velocidade variável | Não exportado | Aproximado | Não exportado | Não exportado | Não exportado |
| Transições de corte e fades | Aproximado | Aproximado | Apenas fades de borda | Aproximado | Dissoluções (`D`) |
| Transformação e recorte (com quadros-chave) | Aproximado | Aproximado | Aproximado | Não exportado | Não exportado |
| Opacidade e modos de mesclagem | Compatível | Compatível | Compatível | Aproximado | Não exportado |
| Efeitos visuais e cor | Aproximado | Aproximado | Aproximado | Não exportado | Não exportado |
| Ganho de áudio, pan e efeitos | Aproximado | Aproximado | Aproximado | Aproximado | Não exportado |
| Títulos e geradores | Aproximado | Aproximado | Aproximado | Aproximado | Não exportado |
| Legendas | Não exportado | Aproximado | Não exportado | Não exportado | Não exportado |
| Sequências aninhadas / dobradas | Aproximado | Aproximado | Aproximado | Aproximado | Não exportado |
| Marcadores e comentários | Aproximado | Aproximado | Aproximado | Aproximado | Aproximado (`* LOC:`) |
| Limites de taxa de quadros | Inteira ou NTSC | Qualquer taxa racional | Qualquer taxa racional | Qualquer taxa racional | 23,976, 24, 25, 29,97, 30 fps |

<span id="media-handling-on-import"></span>

## Tratamento de mídia

- **Na importação**: Mantenha as mídias referenciadas nos caminhos registrados
  na linha do tempo de origem (ou nas mesmas pastas relativas ao mover um
  projeto entre máquinas). Ao salvar o projeto convertido, os fluxos de cada
  arquivo MKV ou WebM referenciado são copiados sem recodificação. O Shrimply
  usa MP4 quando consegue preservar todas as faixas e MKV para VP8 ou outros
  fluxos que exigem Matroska. Clipes que compartilham a mesma origem usam uma
  única cópia ao lado do novo arquivo `.shrimplydb`. Você pode revincular mídias
  ausentes no Shrimply.
- **Na exportação**: As linhas do tempo exportadas vinculam diretamente aos
  arquivos de mídia locais originais, portanto envie os arquivos de origem junto
  com a linha do tempo exportada e revincule-os se movê-los. Mídias vinculadas
  ou incorporadas precisam ser revinculadas a arquivos locais antes de exportar
  uma linha do tempo.

Para renderizar uma linha do tempo importada pelo terminal, abra-a e salve-a
como `.shrimplydb` no editor primeiro; consulte a [CLI](cli.md#render-a-project).
