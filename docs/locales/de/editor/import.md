# Importieren

Wähle auf dem Desktop **Projekt öffnen** und wähle eine Projekt- oder
Zeitleistendatei aus. Lege anschließend fest, wo das konvertierte
`.shrimp`-Projekt gespeichert werden soll. Prüfe die Importwarnungen und
vergleiche den konvertierten Schnitt mit dem Original, bevor du fortfährst.

## Unterstützte Projektformate

| Editor oder Format | Dateien |
| --- | --- |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| Sony / MAGIX VEGAS Pro | `.veg` |

Wenn der Dateiauswahldialog ein `.fcpxmld`-Paket als Ordner anzeigt, öffne
`Info.fcpxml` darin.

## Medienhandhabung beim Import

Halte referenzierte Medien unter den Pfaden der Quell-Zeitleiste verfügbar.
Beim Speichern des importierten Projekts werden neu gemuxte MKV- und
WebM-Medien als MP4 neben der neuen `.shrimp`-Datei abgelegt. Clips, die eine
Quelle teilen, verwenden gemeinsam eine einzige MP4-Datei. Verknüpfe fehlende
MKV- oder WebM-Dateien vor dem Import neu. Andere fehlende Dateien bleiben für
eine spätere Neuverknüpfung in Shrimply verlinkt.

Um eine importierte Zeitleiste über das Terminal zu rendern, öffne und speichere
sie zuerst als `.shrimp` im Editor. Siehe [CLI](cli.md#render-a-project).

## VEGAS Pro

Öffne die ursprüngliche `.veg`-Datei und behalte die relativen Medienpfade bei. Shrimply übernimmt Spuren, Schnitte, In- und Out-Punkte sowie Gruppen. Marker werden zu Kommentaren. Prüfe Geschwindigkeit und Blenden. Rendere Titel, generierte Medien, verschachtelte Projekte und Effekte, die du behalten möchtest, vor dem Import in VEGAS.
