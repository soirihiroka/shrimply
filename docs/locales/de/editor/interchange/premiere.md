# Adobe Premiere Pro

Shrimply importiert native Premiere Pro-Projekte (`.prproj`) sowie ältere Final
Cut Pro 7-XML-Dateien (`.xml`, `xmeml`-Wurzelelement) und exportiert FCP7 XML
(`.xml`) für Premiere Pro. Wähle in Premiere Pro **Datei → Exportieren → Final
Cut Pro XML**, um eine Sequenz zu exportieren (siehe
[Adobes Anleitung zum XML-Export](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html)).
Ältere `xmeml`-Dateien aus anderen Editoren, einschließlich DaVinci Resolve,
folgen denselben Regeln. Siehe
[Zeitleisten-Austausch](../interchange.md#media-handling) für Medienpfade und
die Handhabung von MKV/WebM.

## Import

Nur die unten als **Unterstützt** und **Annähernd** markierten Zeilen werden
konvertiert; alles andere wird ausgelassen.

| Premiere Pro-Funktion | Status | Was du erhältst |
| --- | --- | --- |
| Sequenzauswahl | Annähernd | Es wird nur die erste Sequenz in der Datei importiert. Exportiere eine einzelne Sequenz als XML, um eine andere auszuwählen. |
| Projektname, Bildrate und Leinwandgröße | Unterstützt | Werden aus der Sequenz übernommen. Verwendet die Standard-Leinwandgröße von Shrimply, falls keine Abmessungen vorhanden sind. |
| Video- und Audiospuren | Unterstützt | Spurreihenfolge sowie der aktiviert-/stummgeschaltet-Status bleiben erhalten. |
| Aufgeteilte Stereospuren (`.xml`) | Unterstützt | Gepaarte Stereokanal-Spuren, die von Premiere exportiert wurden, werden wieder zu einer einzigen Spur zusammengeführt. |
| Clips, Schnitte, Lücken, Trimmungen, Stream-Index und Clip-Aktivierung | Unterstützt | Dateibasierte Video-, Bild- und Audioclips behalten ihren Bereich auf der Zeitleiste, Quelltrimmungen, Dauer, Stream-Index (`.xml`), verknüpfte A/V-Gruppen (`.xml`) und den aktiviert-/stummgeschaltet-Status bei. |
| Überlappende Clips | Annähernd | Werden auf benachbarte Spuren verschoben. |
| Lokale Medienpfade | Unterstützt | Werden aus dem Projekt oder der XML-Datei aufgelöst. Native `.prproj`-Dateien greifen zudem auf gespeicherte relative Pfade zurück, wenn Projekt und Medien gemeinsam verschoben werden. Offline-Dateien behalten ihre Pfade zum erneuten Verknüpfen. |
| Konstante Geschwindigkeit, Rückwärtswiedergabe und Standbilder | Annähernd | Vorwärtsgeschwindigkeit, Rückwärtswiedergabe und Standbilder werden sowohl in `.prproj` als auch in `.xml` (`Time Remap`) importiert. Variable Geschwindigkeitsrampen werden ausgelassen. |
| Übergänge | Annähernd | Schnittübergänge (Überblendung, Blende über Farbe, Wischen, Iris, Uhrwischen, Schieben, Drücken, Zoom, Drehung, Kippen, Audio-Überblendungen) und Randblenden werden sowohl in `.prproj` als auch in `.xml` angenähert. |
| Transformation, Zuschneiden, Deckkraft und Mischmodi (`.xml`) | Annähernd | Bewegung (Position, Skalierung, Drehung, Ankerpunkt), Zuschneiden, Deckkraft (einschließlich Keyframes) und `<compositeMode>`-Mischmodi werden aus `.xml` importiert. In `.prproj` ausgelassen. |
| Audiopegel, Panorama und gängige Filter (`.xml`) | Annähernd | Audiopegel, Panorama (einschließlich Keyframes) und erkannte Video-/Audiofilter werden aus `.xml` angenähert. In `.prproj` ausgelassen. |
| Verschachtelte Sequenzen, Farbflächen, Farbbalken und Texttitel (`.xml`) | Annähernd | Verschachtelte `<sequence>`-Elemente werden zu eingeklappten Sequenzen; Farbflächen-, Balken- und Textgeneratoren werden in `.xml` zu Hintergründen oder bearbeitbaren Textclips. In `.prproj` ausgelassen. |
| Sequenz- und Clip-Marker (`.xml`) | Annähernd | Sequenzmarker werden zu farblich passenden Kommentaren; Clip-Marker werden in `.xml` an Clips angehängt. In `.prproj` ausgelassen. |
| Multicam-Clips, Datenspuren, Untertitel und Mixer-Routing | Nicht importiert | Ausgelassen. |

## Export

Wähle **Final Cut Pro 7 XML (`.xml`)** unter **Exportieren → Dateityp**.
Erfordert eine ganzzahlige oder NTSC-Bildrate.

| Shrimply-Funktion | Status | Was Premiere Pro erhält |
| --- | --- | --- |
| Sequenzeinstellungen, Spuren, Schnitte, Trimmungen und Stream-Index | Unterstützt | Leinwandgröße, Bildrate, Video-/Audiospuren, Spur- und Clip-Aktivierung, verknüpfte A/V-Gruppen (`<link>`) und `<sourcetrack>`-Stream-Index. |
| Konstante Geschwindigkeit, Rückwärtswiedergabe und Standbilder | Unterstützt | Wird als `Time Remap` exportiert (`speed`-Prozentsatz und `reverse`-Flag). Variable Geschwindigkeitsrampen werden ausgelassen. |
| Schnittübergänge und Randblenden | Annähernd | Schnittübergänge zwischen angrenzenden Clips und Clip-Ein-/Ausblendungen werden als `<transitionitem>`-Elemente exportiert. |
| Transformation, Zuschneiden, Deckkraft und Mischmodi | Annähernd | Bewegung (Skalierung, Drehung, Mittelpunkt, Ankerpunkt), Zuschneiden und Deckkraft werden mit Keyframes exportiert; Mischmodi werden über `<compositeMode>` exportiert. |
| Visuelle und Audio-Modifikatoren | Annähernd | Erkannte Videomodifikatoren (Weichzeichnen, Schärfen, Vignette, Invertieren, Glühen, Chroma-/Luma-Key, Farbkorrektur/-grading, LUT, Spiegeln, Verpixeln, Posterisieren, Schwellenwert, Prägen, Kantenerkennung, Objektivverzerrung, Körnung, Schlagschatten) und Audiomodifikatoren (Tief-/Hochpassfilter, Tonhöhe, EQ, Kompressor, Limiter, Noise Gate, Echo, Chorus, Tremolo, Hall, Verzerrung, Lautheit) werden als `<filter>`-Knoten mit Keyframe-Parametern exportiert. |
| Audio-Gain und Panorama | Annähernd | Kombinierter Clip- und Spur-Gain wird als Audio Levels exportiert (mit Keyframes); Panorama wird als Audio Pan exportiert (mit Keyframes). |
| Generatoren und Textclips | Annähernd | Volltonfarbe, Testbild, Weißes Rauschen und Textclips werden als `<generatoritem>`-Elemente exportiert. |
| Eingeklappte Sequenzen | Annähernd | Werden als verschachtelte `<sequence>`-Elemente innerhalb von `<clipitem>` exportiert. |
| Zeitleisten-Kommentare und Clip-Marker | Annähernd | Werden als farblich passende Sequenz- und Clip-`<marker>`-Elemente exportiert. |
| Untertitel und Effektmasken | Nicht exportiert | Ausgelassen; exportiere Untertitel separat über [Exportieren](../export.md#captions-and-plain-text). |
