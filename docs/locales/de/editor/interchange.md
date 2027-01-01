# Zeitleisten-Austausch

Shrimply importiert Projekt- und Zeitleistendateien aus anderen Videoeditoren
und exportiert bearbeitbare Zeitleisten wieder zurück, ohne deine Medien zu
decodieren oder neu zu codieren.

- **Importieren**: Wähle auf dem Desktop **Projekt öffnen**, wähle eine
  Projekt- oder Zeitleistendatei aus einem anderen Editor aus und lege fest, wo
  das konvertierte `.shrimplydb`-Projekt gespeichert werden soll. Prüfe alle
  Konvertierungswarnungen und vergleiche die Zeitleiste mit dem ursprünglichen
  Schnitt, bevor du fortfährst.
- **Exportieren**: Klicke auf **Exportieren** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>)
  und wähle unter **Exportieren → Dateityp** ein Zeitleistenformat, um die
  Bearbeitung in einer anderen App fortzusetzen. Informationen zu gerenderten
  Video-, Audio- oder Untertiteldateien findest du unter [Exportieren](export.md).

## Unterstützte Editoren und Formate

Öffne eine beliebige Editor- oder Formatseite für detaillierte Import- und
Exporttabellen, genaue Konvertierungsregeln und Hinweise.

| Editor oder Format | Import | Export |
| --- | --- | --- |
| [Adobe Premiere Pro](interchange/premiere.md) | `.prproj`, FCP7 XML (`.xml`) | FCP7 XML (`.xml`) |
| [Final Cut Pro](interchange/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), FCP7 XML (`.xml`) | `.fcpxml`, FCP7 XML (`.xml`) |
| [DaVinci Resolve](interchange/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` | `.otio`, `.fcpxml`, `.xml`, `.edl` |
| [Kdenlive](interchange/kdenlive.md) | `.kdenlive` | `.kdenlive`, `.otio` |
| [VEGAS Pro](interchange/vegas.md) | `.veg` | Keine |
| [OpenTimelineIO](interchange/otio.md) | `.otio` | `.otio` |
| [CMX 3600 EDL](interchange/edl.md) | Keine | `.edl` |

Wenn dein Dateiauswahldialog ein `.fcpxmld`-Paket als Ordner öffnet, wähle
`Info.fcpxml` darin aus.

## Import-Funktionsmatrix

| Funktion | Premiere (`.prproj`) | FCP7 XML (`.xml`) | Final Cut Pro (`.fcpxml`) | Resolve (`.drp` / `.drt`) | VEGAS (`.veg`) | Kdenlive (`.kdenlive`) | OTIO (`.otio`) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spuren, Schnitte, Lücken, Trims | Unterstützt | Unterstützt | Unterstützt | Unterstützt | Unterstützt | Unterstützt | Unterstützt |
| Spur-/Clip-Aktivierung | Unterstützt | Unterstützt | Unterstützt | Annähernd | Unterstützt | Unterstützt | Unterstützt |
| Alternative Medienstreams | Nicht importiert | Unterstützt | Unterstützt | Unterstützt | Annähernd | Unterstützt | Annähernd |
| Geschwindigkeit, Rückwärts, Standbild | Annähernd | Annähernd | Annähernd | Nicht importiert | Annähernd | Unterstützt | Annähernd |
| Schnittübergänge & Blenden | Annähernd | Annähernd | Annähernd | Annähernd | Annähernd | Annähernd | Annähernd |
| Transformation & Zuschneiden (mit Keyframes) | Nicht importiert | Annähernd | Annähernd | Nicht importiert | Nicht importiert | Annähernd | Nicht importiert |
| Deckkraft & Mischmodi | Nicht importiert | Unterstützt | Unterstützt | Nicht importiert | Annähernd | Unterstützt | Annähernd |
| Visuelle Effekte & Farbe | Nicht importiert | Annähernd | Annähernd | Nicht importiert | Nicht importiert | Annähernd | Nicht importiert |
| Audio-Gain, Panorama & Effekte | Nicht importiert | Annähernd | Annähernd | Nicht importiert | Annähernd | Annähernd | Annähernd |
| Titel & Generatoren | Nicht importiert | Annähernd | Annähernd | Nicht importiert | Nicht importiert | Annähernd | Annähernd |
| Untertitel | Nicht importiert | Nicht importiert | Annähernd | Annähernd | Nicht importiert | Annähernd | Nicht importiert |
| Verschachtelte / eingeklappte Sequenzen | Nicht importiert | Annähernd | Annähernd | Annähernd | Nicht importiert | Annähernd | Annähernd |
| Marker & Kommentare | Nicht importiert | Annähernd | Annähernd | Nicht importiert | Annähernd | Annähernd | Annähernd |

## Export-Funktionsmatrix

| Funktion | FCP7 XML (`.xml`) | Final Cut Pro (`.fcpxml`) | Kdenlive (`.kdenlive`) | OpenTimelineIO (`.otio`) | CMX 3600 EDL (`.edl`) |
| --- | --- | --- | --- | --- | --- |
| Spuren, Schnitte, Lücken, Trims | Unterstützt | Unterstützt | Unterstützt | Unterstützt | Nur eine Videospur |
| Spur- & Clip-Aktivierung | Unterstützt | Unterstützt | Unterstützt | Unterstützt | Nur aktivierte Clips |
| Alternative Medienstreams | Unterstützt | Unterstützt | Unterstützt | Annähernd | Nicht exportiert |
| Geschwindigkeit, Rückwärts, Standbild | Unterstützt | Unterstützt | Unterstützt | Unterstützt | Vorwärtsgeschwindigkeit (`M2`) |
| Variable Geschwindigkeitsrampen | Nicht exportiert | Annähernd | Nicht exportiert | Nicht exportiert | Nicht exportiert |
| Schnittübergänge & Blenden | Annähernd | Annähernd | Nur Randblenden | Annähernd | Überblendungen (`D`) |
| Transformation & Zuschneiden (mit Keyframes) | Annähernd | Annähernd | Annähernd | Nicht exportiert | Nicht exportiert |
| Deckkraft & Mischmodi | Unterstützt | Unterstützt | Unterstützt | Annähernd | Nicht exportiert |
| Visuelle Effekte & Farbe | Annähernd | Annähernd | Annähernd | Nicht exportiert | Nicht exportiert |
| Audio-Gain, Panorama & Effekte | Annähernd | Annähernd | Annähernd | Annähernd | Nicht exportiert |
| Titel & Generatoren | Annähernd | Annähernd | Annähernd | Annähernd | Nicht exportiert |
| Untertitel | Nicht exportiert | Annähernd | Nicht exportiert | Nicht exportiert | Nicht exportiert |
| Verschachtelte / eingeklappte Sequenzen | Annähernd | Annähernd | Annähernd | Annähernd | Nicht exportiert |
| Marker & Kommentare | Annähernd | Annähernd | Annähernd | Annähernd | Annähernd (`* LOC:`) |
| Bildraten-Limits | Ganzzahlig oder NTSC | Beliebige rationale Rate | Beliebige rationale Rate | Beliebige rationale Rate | 23,976, 24, 25, 29,97, 30 fps |

<span id="media-handling-on-import"></span>

## Medienhandhabung

- **Beim Import**: Belasse referenzierte Medien unter den in der
  Quell-Zeitleiste gespeicherten Pfaden (oder in denselben relativen Ordnern,
  wenn du ein Projekt zwischen Rechnern verschiebst). Beim Speichern des
  konvertierten Projekts werden die Streams aus jeder referenzierten MKV- oder
  WebM-Datei ohne Neukodierung kopiert. Shrimply verwendet MP4, wenn alle
  Spuren erhalten bleiben können, und MKV für VP8 oder andere Streams, die
  Matroska benötigen. Clips mit derselben Quelle nutzen eine gemeinsame Kopie
  neben der neuen `.shrimplydb`-Datei. Fehlende Medien kannst du in Shrimply
  neu verknüpfen.
- **Beim Export**: Exportierte Zeitleisten verweisen direkt auf die
  ursprünglichen lokalen Mediendateien; gib die Quelldateien daher zusammen
  mit der exportierten Zeitleiste weiter und verknüpfe sie neu, wenn du sie
  verschiebst. Gebundene/eingebettete Medien müssen vor dem Export einer
  Zeitleiste wieder mit lokalen Dateien verknüpft werden.

Um eine importierte Zeitleiste über das Terminal zu rendern, öffne und speichere
sie zuerst als `.shrimplydb` im Editor; siehe [CLI](cli.md#render-a-project).
