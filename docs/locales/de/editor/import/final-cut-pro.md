# Final Cut Pro

Öffne einen Final-Cut-Pro-XML-Export (`.fcpxml`) oder ein Bundle
(`.fcpxmld`). Falls der Dateiauswahldialog `.fcpxmld` als Ordner öffnet, wähle
darin `Info.fcpxml` aus. Aktiviere in Final Cut Pro die Zeitleiste und wähle
**Ablage → XML exportieren**. Für älteres Final Cut Pro 7 XML (`.xml`,
`xmeml`-Wurzelelement) siehe [Adobe Premiere Pro](premiere.md). Siehe
[Importieren](../import.md#media-handling-on-import) für die Handhabung von MKV
und WebM.

Nur die unten mit **Unterstützt** und **Angenähert** markierten Zeilen werden
konvertiert; alles andere wird ausgelassen.

| Final-Cut-Pro-Funktion | Status | Was du erhältst |
| --- | --- | --- |
| Projektauswahl | Angenähert | Nur die erste Projekt-Zeitleiste im Export wird importiert. Exportiere jeweils ein Projekt auf einmal für separate Shrimply-Projekte. |
| Projektname, Leinwandgröße und Bildrate | Unterstützt | Der Projektname stammt aus dem Projektelement (fällt auf den Dateinamen zurück); Leinwandgröße und Bildrate stammen aus dem Sequenzformat (oder vordefinierten Formatnamen) und fallen auf die Shrimply-Standardwerte zurück, wenn sie fehlen. |
| Storylines, verbundene Clips und Lücken | Unterstützt | Primäre Storyline, sekundäre Storylines, verbundene Lanes und Lücken beginnend bei null ab `tcStart`. Sub-Frame-Schnitte rasten am Frame-Raster ein; Schnitte kürzer als ein Frame werden übersprungen. |
| Video-, Standbild- und Audioclips | Unterstützt | Dateibasierte Clips behalten Trimmungen, geteilte Audioschnitte, Stream-Auswahl, Aktivierungsstatus sowie Video-/Audio-Gruppierung. Audiospuren werden nach Lane und Rolle getrennt. |
| Medienreferenzen und Proxys | Unterstützt | Löst `file:`-URLs und Pfade relativ zum XML-Ordner auf. Bevorzugt Originalmedien und fällt auf Proxys zurück, wenn kein Originalpfad vorhanden ist. Lokale Offline-Dateien behalten ihre Pfade zum erneuten Verknüpfen. |
| Compound- und synchronisierte Clips | Angenähert | Werden auf bearbeitbare Clips auf der Zeitleiste reduziert. Visuelle Anpassungen auf Containerebene werden ausgelassen. |
| Multicam-Clips | Angenähert | Werden auf explizit ausgewählte Kamerawinkel reduziert. Clips ohne explizite Winkelauswahl werden übersprungen. |
| Auditions | Angenähert | Nur der aktive Clip wird importiert. |
| Räumliche Anpassung und Transformation | Angenähert | Statisches Einpassen, Füllen, Ohne, Skalierung, Position, Ankerpunkt und Drehung auf Medienclips. Keyframe-Animationen werden auf statische Werte reduziert; Anpassungen an Containern oder Titeln werden ausgelassen. |
| Deckkraft und Mischmodi | Angenähert | Statische Deckkraft auf Medienclips bleibt erhalten; alle Mischmodi werden zu Normal. |
| Clip-Lautstärke und Audiokanäle | Angenähert | Statische dB-Lautstärke (einschließlich Container-Verstärkung) wird übernommen; Audio wird stummgeschaltet, wenn alle Kanäle oder Rollen deaktiviert sind. Animierte Lautstärke wird auf statische Werte reduziert. |
| Untertitel und Titel | Angenähert | Timing und bearbeitbarer Text werden mit dem Standardstil von Shrimply übernommen (Untertitel nach Rolle gruppiert; Titel als Textclips). Titel ohne Text werden übersprungen. |
| Marker und Kapitelmarker | Angenähert | Werden zu Kommentaren mit ihrem Text und ihrer Dauer (mindestens ein Frame). |
| Übergänge | Nicht importiert | Werden zu harten Schnitten. |
| Retiming (`timeMap`, `conform-rate`) | Nicht importiert | Ausgelassen. |
| Effekte, Masken, Farbkorrekturen, Generatoren und Motion-Vorlagen | Nicht importiert | Ausgelassen. |
