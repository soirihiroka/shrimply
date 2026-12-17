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
Rechnern verschiebst). Beim Speichern des konvertierten Projekts werden
referenzierte MKV- und WebM-Quellen verlustfrei als MP4 neben der neuen
`.shrimp`-Datei neu gemuxed, wobei Clips mit derselben Quelle eine einzige
MP4-Datei teilen. Verknüpfe fehlende MKV- oder WebM-Dateien vor dem Konvertieren
im ursprünglichen Editor neu; andere Offline-Dateien behalten ihre gespeicherten
Pfade, sodass du sie in Shrimply neu verknüpfen kannst.

Um eine importierte Zeitleiste über das Terminal zu rendern, öffne und speichere
sie zuerst als `.shrimp` im Editor; siehe [CLI](cli.md#render-a-project).
