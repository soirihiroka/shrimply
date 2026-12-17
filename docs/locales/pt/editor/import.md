# Importar

No desktop, escolha **Abrir projeto**, selecione um arquivo de projeto ou linha
do tempo de outro editor de vídeo e escolha onde salvar o projeto `.shrimp`
convertido. Revise os avisos de conversão e confira a linha do tempo em relação
à edição original antes de continuar.

## Formatos de projeto e linha do tempo suportados

| Editor ou formato | Arquivos aceitos |
| --- | --- |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| [VEGAS Pro](import/vegas.md) | `.veg` |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |

Se o seletor de arquivos abrir um pacote `.fcpxmld` como uma pasta, selecione
`Info.fcpxml` dentro dele.

## Tratamento de mídia na importação

Mantenha as mídias referenciadas nos caminhos registrados na linha do tempo de
origem (ou nas mesmas pastas relativas ao mover um projeto entre máquinas).
Salvar o projeto convertido faz o remux sem perdas das fontes MKV e WebM
referenciadas para MP4 ao lado do novo arquivo `.shrimp`, compartilhando um
único MP4 entre clipes que referenciam a mesma fonte. Revincule arquivos MKV ou
WebM ausentes no editor original antes de converter; outros arquivos offline
mantêm seus caminhos salvos para que você possa revinculá-los no Shrimply.

Para renderizar uma linha do tempo importada pelo terminal, abra-a e salve-a
como `.shrimp` no editor primeiro; consulte a [CLI](cli.md#render-a-project).
