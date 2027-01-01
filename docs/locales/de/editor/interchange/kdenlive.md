# Kdenlive

Shrimply importiert und exportiert Kdenlive-Projektdateien (`.kdenlive`, MLT XML).
Der Import verwendet die ursprünglichen Medienpfade und ignoriert Proxys; der
Export schreibt ein eigenständiges `.kdenlive`-Projekt, das auf deine lokalen
Mediendateien verweist. Siehe
[Zeitleisten-Austausch](../interchange.md#media-handling) für Medienpfade und
die Handhabung von MKV/WebM.

Nur Zeilen mit dem Status **Unterstützt** und **Annähernd** werden
übertragen; alles andere wird ausgelassen.

## Projekt und Zeitleiste

| Kdenlive-Funktion | Import | Export | Hinweise |
| --- | --- | --- | --- |
| Bildrate und Leinwandgröße | Unterstützt | Unterstützt | Aus dem MLT-`<profile>` gelesen und dorthin geschrieben. |
| Pixelseitenverhältnis, Scan-Modus, Farbmetadaten, Profilname und Audioeinstellungen | Nicht importiert | Nicht exportiert | Shrimply behält beim Import seine eigenen Standardwerte bei und schreibt beim Export progressive 709-Metadaten mit quadratischen Pixeln. |
| Projektname | Annähernd | Unterstützt | Der Import verwendet den `.kdenlive`-Dateinamen; der Export schreibt den Shrimply-Projektnamen auf den Hauptsequenz-Tractor. |
| Reihenfolge der Video- und Audiospuren | Unterstützt | Unterstützt | Schwarz- und Zeitleistenvorschau-Spuren werden beim Import ignoriert; der Export erstellt einen Standard-`black_track` sowie Audio- und Video-Spur-Tractoren. |
| Aktivierungsstatus der Spur | Unterstützt | Unterstützt | Wird auf das MLT-Attribut `hide` (`audio`, `video` oder `both`) und zurück abgebildet. |
| Spur-Audio-Gain | Annähernd | Unterstützt | Konstante Spur-`volume`-/`gain`-Filter werden direkt auf Shrimply-Audio-Spur-Gain und zurück abgebildet. |
| Lücken, Clip-Positionen, In-/Out-Trims und Quelldauern | Unterstützt | Unterstützt | Positionen, `<blank>`-Lücken und inklusive MLT-`in`/`out`-Trims folgen der Bildrate des Projekts. |
| Beide Ebenen einer Kdenlive-Spur | Annähernd | Nicht exportiert | Beim Import wird jede nicht leere Ebene zu einer eigenen Spur und Überblendungen zwischen Ebenen entfallen. |
| Verschachtelte Sequenzen | Annähernd | Annähernd | Verwendete verschachtelte Sequenzen werden beim Import zu eingeklappten Sequenzen und beim Export zu verschachtelten `<tractor>`-Sequenzen in `main_bin`. |
| Mischungen, Überblendungen, Wischblenden und Kompositionen | Nicht importiert | Nicht exportiert | Mischungen und Kompositionen auf Spurebene entfallen; Clip-Randblenden werden unterstützt (siehe Video-/Audioeffekte unten). |
| Zeitleisten-Hilfslinien und Clip-Marker | Annähernd | Annähernd | Sequenz-Hilfslinien und Kategoriefarben werden auf Zeitleisten-Kommentare und zurück abgebildet; Clip-Marker werden über `kdenlive:markers` angehängt. Punkt-Hilfslinien verwenden beim Import einen Frame. |
| Clip-Gruppen, Zonen, Notizen, Bin-Ordner, Vorschaubilder und ungenutzte Bin-Clips | Nicht importiert | Nicht exportiert | Entfallen. |

## Medien und Generatoren

| Kdenlive-Quelle | Import | Export | Hinweise |
| --- | --- | --- | --- |
| Video- und Audiodateien | Unterstützt | Unterstützt | Behält den ausgewählten Video-/Audiostream (`vstream`/`astream`) und den deaktivierten Clip-Status bei. |
| JPEG, PNG, WebP, BMP, TIFF, GIF, SVG und PDF | Unterstützt | Unterstützt | Als Bilder importiert (bei PDF die erste Seite); als lokale `avformat`-Producer exportiert. |
| Krita- und PSD-Bilder mit Ebenen | Unterstützt | Unterstützt | Ebenen werden mit Nearest-Neighbor-Skalierung importiert. |
| Konstante Geschwindigkeit, Rückwärtswiedergabe und Tonhöhenerhalt | Unterstützt | Unterstützt | Übertragung über MLT `timewarp` (`warp_speed`, `warp_resource`, `warp_pitch`). Standbilder werden mit dem MLT-Filter `freeze` exportiert. |
| Variable Geschwindigkeit (Time Remap) | Nicht importiert | Nicht exportiert | Geschwindigkeitsrampen werden ausgelassen; verwende `.fcpxml` für Geschwindigkeitsrampen. |
| Quellabmessungen, Stream-Auswahl und Mediendrehung | Unterstützt | Unterstützt | Die Stream-Auswahl wird in beide Richtungen übertragen; EXIF-/Container-Drehung wird beim Import ausgelesen. |
| Proxys | Annähernd | Nicht exportiert | Der Import verwendet immer den Originaldateipfad und ignoriert Proxys. |
| Volltonfarbe | Unterstützt | Unterstützt | Übertragung über den MLT-`color`-Producer inklusive Alpha. |
| Farbbalken | Annähernd | Annähernd | Abgebildet zwischen `frei0r.test_pat_B` und Shrimplys Testbild. |
| Weißes Rauschen | Annähernd | Annähernd | Abgebildet zwischen MLT `noise` und Shrimplys Weißes-Rauschen-Generator. |
| Zähler einschließlich Piepton | Annähernd | Nicht exportiert | Wird als animierter Text plus 1-kHz-Sinus-Clips mit einem Frame Länge importiert. |
| Titel-Clips (`kdenlivetitle`) | Nicht importiert | Annähernd | Der Export schreibt Shrimply-Textclips als `kdenlivetitle`-XML (`QGraphicsTextItem`) mit Schriftart, Größe, Farbe, Fett/Kursiv und Ausrichtung. |
| Bildsequenzen, Diashows und Platzhalter für fehlende Medien | Nicht importiert | Nicht exportiert | Pfade fehlender Medien bleiben beim Import zum erneuten Verknüpfen erhalten. |

Farbbalken-, Weißes-Rauschen- und Zähler-Clips in Kdenlive-Projekten werden
üblicherweise in separaten `.mlt`-Dateien neben dem Projekt gespeichert; diese
Dateien müssen während des Imports lesbar sein.

## Videoeffekte

Beim Import werden nur aktivierte Effekte auf einem Zeitleisten-Clip
importiert (Effekte auf dem Bin-Clip, der Spur oder der Sequenz werden
übersprungen).

| Kdenlive-Effekt | Import | Export | Hinweise |
| --- | --- | --- | --- |
| Transformieren (`qtblend`) | Annähernd | Annähernd | Position, Skalierung, Drehung, Deckkraft und Keyframes werden in beide Richtungen übertragen (einschließlich nicht-uniformer Skalierung). Gestapelte Transformationen werden beim Import kombiniert. |
| Mischmodi (`qtblend`) | Unterstützt | Unterstützt | Normal, Addieren, Multiplizieren, Negativ multiplizieren, Ineinanderkopieren, Abdunkeln, Aufhellen, Farbig abwedeln, Farbig nachbelichten, Hartes Licht, Weiches Licht, Differenz und Ausschluss werden nativ zugeordnet. Unerkannte Modi werden zu Normal. |
| Zuschneiden (`qtcrop`) | Annähernd | Annähernd | Ein animierter rechteckiger Zuschnitt wird in beide Richtungen übertragen. Abgerundete, kreisförmige oder farbige Auffüllungen werden beim Import zu einem einfachen Rechteck. |
| Gaußscher, Box- und Richtungsweichzeichner | Annähernd | Annähernd | `avfilter.gblur` behält RGB-/Alpha-/RGBA-Ebenen und Keyframes bei; `avfilter.dblur` behält Radius und Winkel bei; Box-Weichzeichner wird beim Import durch Gaußschen Weichzeichner angenähert. |
| Chroma-Key und Luma-Key | Annähernd | Annähernd | `chroma` (Key-Farbe, Ähnlichkeit) und `frei0r.lumakey` (Schwellenwert, Weichheit, Invertieren) werden mit Keyframes übertragen. |
| Lift / Gamma / Gain und Weißabgleich | Unterstützt | Unterstützt | RGB-`lift_gamma_gain` pro Kanal und `frei0r.colgate` (Kelvin-Temperatur) werden mit Keyframes auf Shrimply-Farbgrading und zurück abgebildet. |
| Sättigung, Farbtonverschiebung, Helligkeit, Kontrast und `avfilter.eq` | Unterstützt | Unterstützt | Werden mit Keyframes auf Farbkorrektur und zurück abgebildet (`avfilter.eq`, `frei0r.hueshift0r`, `brightness`). |
| 3D-LUT (`avfilter.lut3d`) | Unterstützt | Unterstützt | Überträgt den LUT-Dateipfad direkt. |
| Invertieren, Spiegeln / Kippen, Verpixeln, Vignette, Schärfen, Duoton, Posterisieren, Schwellenwert, Glühen, Prägen, Kantenerkennung, Kaleidoskop, Objektivverzerrung, Chromatische Aberration, Glitch, Rauschen / Körnung, Dithering | Annähernd | Annähernd | Werden auf die passenden MLT-/`frei0r`-/`avfilter`-Effekte und zurück abgebildet, inklusive animierter Parameter, wo unterstützt. |
| Aus Schwarz einblenden oder zu Schwarz ausblenden | Unterstützt | Unterstützt | Werden auf Clip-Ein- und -Ausblendungen (`fade_from_black`, `fade_to_black`) und zurück abgebildet. |
| Selektive Farbkorrektur, radiale Unschärfe / Zoom-Unschärfe, Schlagschatten und andere Videoeffekte | Nicht importiert | Nicht exportiert | Ausgelassen. |

## Effektmasken

| Kdenlive-Maske | Import | Export | Hinweise |
| --- | --- | --- | --- |
| Rechteckige und elliptische Alpha-Formen (`mask_start-frei0r.alphaspot`) | Annähernd | Annähernd | Überträgt Position, Größe, Drehung, weiche Kante, Invertieren und Keyframes für alle oben aufgeführten unterstützten Raster-Videomodifikatoren. |
| Andere Maskenformen, Modi, verschachtelte Gruppen oder Gruppen mit nicht unterstützten Effekten | Nicht importiert | Nicht exportiert | Ausgelassen. |

## Audioeffekte

| Kdenlive-Audiofunktion | Import | Export | Hinweise |
| --- | --- | --- | --- |
| Clip-Ein- und Ausblendung | Unterstützt | Unterstützt | Werden auf Clip-Audio-Blenden (`fadein`, `fadeout`) und zurück abgebildet. |
| Konstante Verstärkung und animierte Lautstärke | Unterstützt | Unterstützt | Werden auf den Dezibel-Gain-Modifikator (`volume`) mit Keyframes und zurück abgebildet. |
| Spur-Lautstärke / -Gain | Annähernd | Unterstützt | Konstanter Spur-Gain wird auf Spur-`<filter mlt_service="volume">` und zurück abgebildet. |
| Panorama / Balance, Tiefpass-/Hochpassfilter, Tonhöhenverschiebung, 3-Band-EQ, Kompressor, Limiter, Noise Gate, Echo, Chorus, Tremolo, Lautheitsnormalisierung | Annähernd | Annähernd | Werden auf `panner`, `avfilter.lowpass`, `avfilter.highpass`, `rbpitch`, `ladspa.1197`, `avfilter.acompressor`, `avfilter.alimiter`, `avfilter.agate`, `avfilter.aecho`, `avfilter.chorus`, `avfilter.tremolo` und `loudness` mit Keyframes und zurück abgebildet. |
| Hall, Verzerrung und jeder andere Audioeffekt | Nicht importiert | Nicht exportiert | Ausgelassen. |

## Untertitel

| Kdenlive-Untertitelfunktion | Import | Export | Hinweise |
| --- | --- | --- | --- |
| Untertitel in der aktiven Sequenz (ASS) | Annähernd | Nicht exportiert | Beim Import werden Timing, Text, Zeilenumbrüche und geschützte Leerzeichen mit zentriertem Standardstil unten übernommen; ausgeblendete Spuren bleiben deaktiviert. Speichere für den Export eigenständige ASS-Untertitel über [Exportieren](../export.md#captions-and-plain-text). |
| Untertitel in verschachtelten Sequenzen und andere Untertitelformate | Nicht importiert | Nicht exportiert | Ausgelassen. |

## Wann der Import abbricht

Der Import schreibt nichts, wenn die Projektstruktur ungültig ist oder wenn ein
unterstützter Effekt oder eine benötigte angehängte Datei fehlerhaft ist. Dazu
gehören eine beschädigte Projektdatei, eine fehlende Bildrate oder Zeitleiste,
ungültige Werte in einem unterstützten Effekt sowie eine unlesbare PDF-,
Ebenenbild-, Untertitel- oder Generatordatei.
