# Importieren

Wähle auf dem Desktop **Projekt öffnen**, wähle eine Projekt- oder
Zeitleistendatei aus einem anderen Videoeditor aus und lege fest, wo das
konvertierte `.shrimp`-Projekt gespeichert werden soll. Prüfe alle
Konvertierungswarnungen und vergleiche die Zeitleiste mit dem ursprünglichen
Schnitt, bevor du fortfährst.

## Unterstützte Projekt- und Zeitleistenformate

| Editor oder Format | Akzeptierte Dateien |
| --- | --- |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| [VEGAS Pro](import/vegas.md) | `.veg` |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |

Wenn dein Dateiauswahldialog ein `.fcpxmld`-Paket als Ordner öffnet, wähle
`Info.fcpxml` darin aus.

## Medienhandhabung beim Import

Belasse referenzierte Medien unter den in der Quell-Zeitleiste gespeicherten
Pfaden (oder in denselben relativen Ordnern, wenn du ein Projekt zwischen
Rechnern verschiebst). Beim Speichern kopiert Shrimply die Streams jeder MKV- oder WebM-Quelle einmal ohne Neukodierung in den Projektordner. Wenn möglich wird MP4 verwendet, für VP8 und bei Bedarf MKV. Fehlende Medien kannst du später neu verknüpfen.

Um eine importierte Zeitleiste über das Terminal zu rendern, öffne und speichere
sie zuerst als `.shrimp` im Editor; siehe [CLI](cli.md#render-a-project).
