# VEGAS Pro

Shrimply importiert Sony- und MAGIX-VEGAS-Pro-Projekte (`.veg`) zusammen mit
ihren Quellmedien. Wenn du das Projekt von Windows verschoben hast, belasse die
Mediendateien in denselben Ordnern relativ zur `.veg`-Datei. Siehe
[Zeitleisten-Austausch](../interchange.md#media-handling) für Medienpfade und
die Handhabung von MKV/WebM.

## Import

Nur die unten als **Unterstützt** und **Annähernd** markierten Zeilen werden
konvertiert; alles andere wird ausgelassen. Ein Projekt muss mindestens ein
unterstütztes dateibasiertes Event enthalten, um konvertiert werden zu können.

| VEGAS Pro-Funktion | Status | Was du erhältst |
| --- | --- | --- |
| Leinwandgröße und Bildrate | Unterstützt | Werden aus den VEGAS-Projekteinstellungen übernommen; Event-Grenzen rasten am Frame-Raster des Projekts ein. |
| Video- und Audiospuren | Unterstützt | Spurreihenfolge und Stummschaltungsstatus der Spuren bleiben erhalten. |
| Überlappende Events auf einer Spur | Annähernd | Werden auf benachbarte Spuren platziert. |
| Dateibasierte Video-, Audio- und Standbild-Events | Unterstützt | Schnitte, Trimmungen, aktive Takes und Event-Gruppen werden übernommen; gruppierte Surround-Kanäle teilen sich einen Audioclip. |
| Wiedergabegeschwindigkeit und rückwärts abgespielte Subclips | Annähernd | Werden konvertiert; überprüfe die Grenzen zeitlich angepasster und umgekehrter Subclips anhand der ursprünglichen Zeitleiste. |
| Event-Deckkraft, Verstärkung (Gain) und Randblenden | Annähernd | Werden konvertiert; prüfe Pegel und Blendenkurven anhand des ursprünglichen Mixes. |
| Marker und Regionen | Annähernd | Werden zu Zeitleisten-Kommentaren, wobei Text und Bereich erhalten bleiben. |
| Titel, generierte Medien und verschachtelte `.veg`-Projekte | Nicht importiert | Werden übersprungen; rendere sie vor dem Konvertieren in VEGAS als Mediendateien. |
| Pan/Crop, Spurbewegung, Effekte, Schleifen, Hüllkurven und Mixer-Routing | Nicht importiert | Ausgelassen; rendere effektlastige Events vor dem Konvertieren in VEGAS. |

## Export

Shrimply exportiert keine nativen `.veg`-Projekte. Um eine Shrimply-Zeitleiste
in VEGAS Pro zu übernehmen, exportiere [Final Cut Pro 7 XML](premiere.md)
(`.xml`) oder [CMX 3600 EDL](edl.md) (`.edl`), oder rendere Zwischenmedien
über [Exportieren](../export.md).
