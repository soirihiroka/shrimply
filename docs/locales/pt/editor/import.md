# Importar

No desktop, escolha **Abrir projeto** e selecione um arquivo de projeto ou linha
do tempo e, em seguida, escolha onde salvar o projeto `.shrimp` convertido.
Verifique os avisos de importação e compare a edição convertida com a original
antes de continuar.

## Formatos de projeto suportados

| Editor ou formato | Arquivos |
| --- | --- |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |

Se o seletor de arquivos exibir um pacote `.fcpxmld` como uma pasta, abra
`Info.fcpxml` dentro dele.

## Tratamento de mídia na importação

Mantenha as mídias referenciadas disponíveis nos caminhos da linha do tempo de
origem. Ao salvar o projeto importado, as mídias MKV e WebM remuxadas são
gravadas como MP4 ao lado do novo arquivo `.shrimp`. Clipes que compartilham
uma origem compartilham um único MP4. Revincule arquivos MKV ou WebM ausentes
antes de importar. Outros arquivos ausentes permanecem vinculados para
revinculação no Shrimply.

Para renderizar uma linha do tempo importada pelo terminal, abra-a e salve-a
como `.shrimp` no editor primeiro. Consulte a [CLI](cli.md#render-a-project).
