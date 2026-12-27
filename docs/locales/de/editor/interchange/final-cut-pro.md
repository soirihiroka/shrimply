# Final Cut Pro

Shrimply importiert und exportiert Final Cut Pro XML (`.fcpxml`) und öffnet
außerdem `.fcpxmld`-Bundles (wähle `Info.fcpxml` im Bundle aus, falls dein
Dateiauswahldialog es als Ordner öffnet). Aktiviere in Final Cut Pro die
Zeitleiste und wähle **Ablage → XML exportieren**. Für älteres Final Cut Pro 7
XML (`.xml`, `xmeml`-Wurzelelement) siehe [Adobe Premiere Pro](premiere.md).
Siehe [Zeitleisten-Austausch](../interchange.md#media-handling) für Medienpfade
und die Handhabung von MKV/WebM.

Nur Zeilen mit dem Status **Unterstützt** und **Angenähert** werden
übertragen; alles andere wird ausgelassen.

| Final-Cut-Pro-Funktion | Import | Export | Hinweise |
| --- | --- | --- | --- |
| Projektauswahl | Angenähert | Unterstützt | Der Import liest die erste Projekt-Zeitleiste; der Export schreibt die aktive Shrimply-Zeitleiste. |
| Projektname, Leinwandgröße und Bildrate | Unterstützt | Unterstützt | Jede rationale Bildrate wird in beide Richtungen unterstützt. |
| Storylines, verbundene Clips, Lanes und Lücken | Unterstützt | Unterstützt | Primäre/sekundäre Storylines, verbundene Lanes und Lücken richten sich am Frame-Raster aus. |
| Video-, Standbild- und Audioclips | Unterstützt | Unterstützt | Dateibasierte Clips behalten Trimmungen, geteilte Audioschnitte, Stream-Auswahl (`srcID`), Aktivierungsstatus und lokale Medienpfade bei. Beim Import werden Proxys als Fallback genutzt, wenn keine Originalmedien vorhanden sind. |
| Compound-, synchronisierte, Multicam- und Audition-Clips | Angenähert | Angenähert | Beim Import werden Compound-/synchronisierte Clips reduziert, Multicam-Clips verwenden den ausgewählten Winkel und Auditions den aktiven Clip. Beim Export werden eingeklappte Sequenzen zu `<media>`-Compound-`<ref-clip>`-Elementen. |
| Räumliche Anpassung, Transformation und Zuschneiden | Angenähert | Angenähert | Skalierung, Position, Ankerpunkt, Drehung und Beschneiden/Zuschneiden (`adjust-crop`) werden samt `<keyframeAnimation>`-Kurven in beide Richtungen übertragen. |
| Deckkraft und Mischmodi | Unterstützt | Unterstützt | Statische und per Keyframes animierte Deckkraft (`adjust-blend`) sowie alle Standard-Mischmodi werden in beide Richtungen übertragen. |
| Retiming (`timeMap`, `conform-rate`) | Angenähert | Angenähert | Konstante Geschwindigkeit, Rückwärtswiedergabe und Standbilder werden nativ übertragen; variable Geschwindigkeitsrampen werden beim Import in abgestufte Geschwindigkeits-Keyframes und beim Export in abgetastete `<timeMap>`-Punkte umgewandelt. |
| Übergänge (`<transition>`) | Angenähert | Angenähert | Schnittübergänge und Video-Randblenden werden auf Storylines (`<spine>`) übertragen; erkannte Übergangstypen werden namentlich zugeordnet. |
| Audiolautstärke, Blenden und Panorama | Angenähert | Angenähert | Statische und per Keyframes animierte dB-Lautstärke (`adjust-volume`), `fadeIn`/`fadeOut` sowie statisches/animiertes `adjust-panner` werden in beide Richtungen übertragen. |
| Gängige Video- und Audiofilter | Angenähert | Angenähert | Erkannte Modifikatoren (Weichzeichnen, Schärfen, Vignette, Invertieren, Glühen, Chroma-/Luma-Key, Farbanpassungen/-grading, LUT, Spiegeln, Verpixeln, Posterisieren, Schwellenwert, Prägen, Kantenerkennung, Objektivverzerrung, Körnung, Schlagschatten, EQ, Tief-/Hochpassfilter, Tonhöhe, Kompressor, Limiter, Noise Gate, Echo, Chorus, Tremolo, Hall, Verzerrung, Lautheit) werden als `<filter-video>`-/ `<filter-audio>`-Effekte mit Keyframe-Parametern übertragen. Unerkannte Effekte und Motion-Vorlagen werden ausgelassen. |
| Volltonfarben-, Balken- und Rausch-Generatoren | Angenähert | Angenähert | Volltonfarbe, SMPTE-Farbbalken / Testbild und Weißes Rauschen werden als `<video>`-Generatorclips übertragen. |
| Titel | Angenähert | Angenähert | Bearbeitbarer Text, Schriftfamilie, Größe, Farbe, Fett/Kursiv, Ausrichtung und visuelle Anpassungen werden über `<title>` übertragen. |
| Untertitel | Angenähert | Angenähert | Untertitelspuren werden als `<caption>`-Elemente mit Timing, Text und Sprachrolle übertragen. |
| Marker und Kapitelmarker | Angenähert | Angenähert | Clip-Marker werden an Clips angehängt; Zeitleisten-Kommentare werden als `<marker>`-Elemente auf dem Spine übertragen. |
