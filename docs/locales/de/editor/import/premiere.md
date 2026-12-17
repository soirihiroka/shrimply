# Adobe Premiere Pro

Öffne ein Premiere Pro-Projekt (`.prproj`) oder einen älteren Final Cut Pro 7-XML-Export (`.xml`, `xmeml`-Wurzelelement). Wähle für XML eine Sequenz in Premiere Pro aus und gehe zu **Datei → Exportieren → Final Cut Pro XML** (siehe [Adobes Anleitung zum XML-Export](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html)). Ältere `xmeml`-Exporte aus anderen Editoren, einschließlich DaVinci Resolve, folgen denselben Konvertierungsregeln. Informationen zum Umgang mit MKV und WebM findest du unter [Importieren](../import.md#media-handling-on-import).

Nur die unten als **Unterstützt** und **Annähernd** markierten Zeilen werden konvertiert; alles andere wird ausgelassen.

| Premiere Pro-Funktion | Status | Ergebnis |
| --- | --- | --- |
| Sequenzauswahl | Annähernd | Es wird nur die erste Sequenz in der Datei importiert. Exportiere eine einzelne Sequenz als XML, um eine andere auszuwählen. |
| Projektname, Bildrate und Leinwandgröße | Unterstützt | Werden aus der Sequenz übernommen. Verwendet die Standard-Leinwandgröße von Shrimply, falls keine Abmessungen vorhanden sind. |
| Video- und Audiospuren | Unterstützt | Spurreihenfolge sowie der aktiviert-/stummgeschaltet-Status bleiben erhalten. |
| Aufgeteilte Stereospuren (`.xml`) | Unterstützt | Gepaarte Stereokanal-Spuren, die von Premiere exportiert wurden, werden wieder zu einer einzigen Spur zusammengeführt. |
| Clips, Schnitte, Lücken, Trimmungen und Clip-Aktivierung | Unterstützt | Dateibasierte Video-, Bild- und Audioclips behalten ihren Bereich auf der Zeitleiste, Quelltrimmungen, Dauer und den aktiviert-/stummgeschaltet-Status bei. |
| Überlappende Clips | Annähernd | Werden auf benachbarte Spuren verschoben. |
| Lokale Medienpfade | Unterstützt | Werden aus dem Projekt oder der XML-Datei aufgelöst. Native `.prproj`-Dateien greifen zudem auf gespeicherte relative Pfade zurück, wenn Projekt und Medien gemeinsam verschoben werden. Offline-Dateien behalten ihre Pfade zum erneuten Verknüpfen. |
| Konstante Vorwärts-Wiedergabegeschwindigkeit | Annähernd | Bleibt in nativen `.prproj`-Dateien erhalten; wird in `.xml` ausgelassen. |
| Übergänge | Nicht importiert | Werden zu harten Schnitten. `.xml` stellt Schnittpositionen um Übergänge herum anhand der Übergangsausrichtung wieder her. |
| Rückwärtsgeschwindigkeit, Standbilder und Time-Remapping | Nicht importiert | Ausgelassen. |
| Datenspuren und Untertitel | Nicht importiert | Ausgelassen. |
| Verschachtelte Sequenzen und Multicam-Clips | Nicht importiert | Ausgelassen. |
| Generatoren, Titel und Grafiken | Nicht importiert | Ausgelassen. |
| Effekte, Keyframes, Marker und Mixer-Routing | Nicht importiert | Ausgelassen. |
