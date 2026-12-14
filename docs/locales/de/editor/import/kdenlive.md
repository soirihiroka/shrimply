# Kdenlive

Das Öffnen einer `.kdenlive`-Datei konvertiert die aktive Zeitleiste in ein neues
Shrimply-Projekt. Dies ist eine Einweg-Konvertierung. Der Import verwendet die
ursprünglichen Medienpfade und ignoriert Proxys. Siehe
[Importieren](../import.md#media-handling-on-import) für die Handhabung von MKV
und WebM.

Nur die unten aufgeführten Zeilen mit dem Status **Unterstützt** und
**Annähernd** werden konvertiert; alles andere wird weggelassen.

## Projekt und Zeitleiste

| Kdenlive-Funktion | Status | Was du erhältst |
| --- | --- | --- |
| Bildrate und Leinwandgröße | Unterstützt | Werden aus dem Projektprofil übernommen. |
| Pixelseitenverhältnis, Scan-Modus, Farbmetadaten, Profilname und Audioeinstellungen | Nicht importiert | Shrimply behält seine eigenen Standardwerte bei. |
| Projektname | Annähernd | Der Dateiname der `.kdenlive`-Datei. Der Projekttitel von Kdenlive wird ignoriert. |
| Reihenfolge der Video- und Audiospuren | Unterstützt | Schwarzspuren und Zeitleistenvorschau-Spuren entfallen. |
| Aktivierungsstatus der Spur | Unterstützt | Die Ausblendungseinstellung von Kdenlive (Audio, Video oder beides) wird zum Ein-/Aus-Status der Spur. |
| Spurnamen, Sperren, Höhe, Einklappstatus, Zielauswahl und Spureffekte | Nicht importiert | Entfallen. |
| Lücken, Clip-Positionen, In-/Out-Trims und Quelldauern | Unterstützt | Positionen, Lücken und Trims folgen der Bildrate des Projekts. |
| Beide Ebenen einer Kdenlive-Spur | Annähernd | Jede nicht leere Ebene wird zu einer eigenen Spur. Überblendungen zwischen Ebenen entfallen. |
| Verschachtelte Sequenzen | Annähernd | Auf der Zeitleiste verwendete Sequenzen werden zu eingeklappten Sequenzen. Ungenutzte Bin-Sequenzen sowie Untertitel innerhalb verschachtelter Sequenzen werden ausgelassen. |
| Mischungen, Überblendungen, Wischblenden und Kompositionen | Nicht importiert | Entfallen. |
| Zeitleisten-Marker und Clip-Marker | Annähernd | Werden zu Kommentaren mit ihrem jeweiligen Text. Die Bereichslänge bleibt erhalten. Punkt-Marker werden zu Kommentaren mit einem Frame Länge. Clip-Marker folgen den Trims und der Geschwindigkeit der jeweiligen Kopie, einschließlich Rückwärtswiedergabe. Marker innerhalb einer verschachtelten Sequenz erscheinen auf der aktiven Zeitleiste. Überlappende Kommentare werden auf separaten Spuren platziert. Ein Clip, der sowohl Audio als auch Video enthält, erzeugt einen Kommentar. Kategoriefarben verwenden die Farbpalette von Shrimply. Die Kommentare verschieben sich nicht, wenn du später den Quell-Clip bearbeitest. |
| Clip-Gruppen, Zonen, Notizen, Bin-Ordner, Vorschaubilder und ungenutzte Bin-Clips | Nicht importiert | Entfallen. |
| Vorschau-Hilfslinien und Zustand der Editor-Oberfläche | Nicht importiert | Entfallen. |

## Medien und Generatoren

| Kdenlive-Quelle | Status | Was du erhältst |
| --- | --- | --- |
| Video- und Audiodateien | Unterstützt | Werden mit dem ausgewählten Video- oder Audiostream importiert. Die Wiedergabe hängt weiterhin von Shrimplys Medienunterstützung ab. |
| JPEG, PNG, WebP, BMP, TIFF, GIF, SVG und PDF | Unterstützt | Werden als Bilder importiert. Bei einer PDF-Datei wird die erste Seite verwendet. |
| Krita- und PSD-Bilder mit Ebenen | Unterstützt | Ebenen werden importiert. Die Skalierung verwendet Nearest-Neighbor. |
| Konstante Geschwindigkeit, Rückwärtswiedergabe und Tonhöhenerhalt | Unterstützt | Geschwindigkeit, Rückwärtswiedergabe und Tonhöhensperre werden übernommen, einschließlich rückwärts getrimmter Bereiche. |
| Variable Geschwindigkeit (Time Remap) | Nicht importiert | Geschwindigkeitsrampen werden ausgelassen. |
| Quellabmessungen, Stream-Auswahl und Mediendrehung | Unterstützt | Werden importiert, sofern sie in der Datei gespeichert sind. |
| Proxys | Annähernd | Es wird die Originaldatei verwendet. Der Proxy wird ignoriert. |
| Volltonfarbe | Unterstützt | Wird als einfarbiger Hintergrund inklusive Transparenz importiert. |
| Farbbalken | Annähernd | Werden als statisches Testbild von Shrimply importiert. Die Balkenstile von Kdenlive stimmen nicht überein, daher entfällt der gewählte Stil. |
| Weißes Rauschen | Annähernd | Wird als Shrimply-Video und -Audio mit weißem Rauschen importiert. Das Rauschmuster und das Stereobild werden nicht nachgebildet, und ein getrimmter Anfang kann abweichen. |
| Zähler einschließlich Piepton | Annähernd | Richtung, Textstil, Drop-Frame-Zählung, Trims und der graue Hintergrund werden zu animiertem Text. Pieptöne werden zu separaten 1-kHz-Sinus-Clips mit einem Frame Länge. Die Schriftart kann abweichen. Die Ringe, das Fadenkreuz und der Zeiger des Uhrhintergrunds werden ausgelassen. |
| Andere Generatoren und Wiedergabelisten | Nicht importiert | Bleiben als Medienpfade erhalten, die Shrimply möglicherweise nicht abspielen kann. |
| Titel-Clips und Titelvorlagen | Nicht importiert | Werden ausgelassen. |
| Bildsequenzen und Diashows | Nicht importiert | Das Diashow-Timing wird ausgelassen. |
| Platzhalter für fehlende Medien | Nicht importiert | Bleiben als fehlend markiert. Shrimply behält den gespeicherten Pfad bei. |

Farbbalken-, Weißes-Rauschen- und Zähler-Clips werden üblicherweise in separaten
`.mlt`-Dateien neben dem Projekt gespeichert. Diese Dateien müssen während des
Imports lesbar sein. Nach der Konvertierung benötigt das Shrimply-Element die
Generatordatei nicht mehr.

## Videoeffekte

Nur aktivierte Effekte auf einem Zeitleisten-Clip werden importiert. Effekte auf
dem Bin-Clip, der Spur oder der Sequenz werden übersprungen.

| Kdenlive-Effekt | Status | Was du erhältst |
| --- | --- | --- |
| Transformieren | Annähernd | Position, Skalierung, Drehung, Ankerpunkt, Deckkraft und deren Keyframes werden übernommen, einschließlich nicht-uniformer Skalierung. Gestapelte Transformationen werden kombiniert. Scherung und Beschneidung in der Mitte eines Stapels können abweichen. |
| Mischmodi „Normal“ und „Negativ multiplizieren“ (Screen) | Unterstützt | Andere Mischmodi werden zu „Normal“. |
| Zuschneiden | Annähernd | Ein animierter rechteckiger Zuschnitt wird übernommen. Abgerundete, kreisförmige oder farbige Auffüllungen werden zu einem einfachen Rechteck. Ein Zuschnitt nach einer Drehung kann der ungedrehten Quelle folgen. |
| Gaußscher Weichzeichner | Annähernd | Das Weichzeichnen nur der Farbe oder nur des Alpha-Kanals bleibt erhalten. Jede andere Kanalauswahl zeichnet das gesamte Bild weich. |
| Chroma-Key | Annähernd | Key-Farbe und Varianz (auf die Ähnlichkeit in Shrimply abgebildet, einschließlich Animation) werden übernommen. Eine animierte Key-Farbe wird zu einer einzelnen Farbe. Andere Key-Einstellungen verwenden Shrimplys Standardwerte. |
| Sättigung | Unterstützt | Wird als Farbkorrektur importiert, einschließlich Animation. |
| Farbtonverschiebung | Unterstützt | Wird als Farbkorrektur importiert, einschließlich Animation. |
| Lift / Gamma / Gain | Annähernd | Der Rotkanal wird zu Helligkeit, Gamma und Wert. Unterschiede zwischen den Kanälen entfallen. |
| Aus Schwarz einblenden oder zu Schwarz ausblenden | Unterstützt | Wird als Clip-Ein- oder Ausblendung importiert. |
| Selektive Farbkorrektur | Nicht importiert | Entfällt. |
| Jeder andere Videoeffekt | Nicht importiert | Entfällt. |

## Effektmasken

| Kdenlive-Maske | Status | Was du erhältst |
| --- | --- | --- |
| Rechteckige und elliptische Alpha-Formen | Annähernd | Deckt Zuschneiden, Gaußscher Weichzeichner, Chroma-Key, Sättigung, Farbtonverschiebung und Lift / Gamma / Gain ab. Die Maske wird auf jeden Modifikator in der Gruppe angewendet. |
| Andere Maskenformen, Modi, verschachtelte Gruppen oder Gruppen mit anderen Effekten | Nicht importiert | Maske und gruppierte Effekte werden ausgelassen. |

## Audioeffekte

| Kdenlive-Audiofunktion | Status | Was du erhältst |
| --- | --- | --- |
| Clip-Ein- und Ausblendung | Unterstützt | Werden als Audio-Blenden importiert. |
| Konstante Verstärkung | Unterstützt | Wird als Dezibel-Verstärkungsmodifikator importiert. |
| Animierte Lautstärke | Unterstützt | Pegel-Keyframes werden zu einem Verstärkungsmodifikator. |
| Jeder andere Audioeffekt | Nicht importiert | Entfällt. |
| Spur-Audioeffekte und Mischung | Nicht importiert | Werden ausgelassen. Es werden nur Effekte auf dem Clip importiert. |

## Untertitel

| Kdenlive-Untertitelfunktion | Status | Was du erhältst |
| --- | --- | --- |
| Untertitel in der aktiven Sequenz (ASS) | Annähernd | Timing, Text, Zeilenumbrüche und geschützte Leerzeichen werden übernommen. |
| Ausgeblendete Untertitel | Unterstützt | Eine ausgeblendete Untertitelspur bleibt deaktiviert. |
| Schriftarten, Konturen, Position und sonstige Stile | Annähernd | Werden durch einen zentrierten Untertitel am unteren Rand ersetzt. |
| Untertitel in verschachtelten Sequenzen und andere Untertitelformate | Nicht importiert | Werden ausgelassen. |

## Wann der Import abbricht

Der Import schreibt nichts, wenn die Projektstruktur ungültig ist oder wenn ein
unterstützter Effekt oder eine benötigte angehängte Datei fehlerhaft ist. Dazu
gehören eine beschädigte Projektdatei, eine fehlende Bildrate oder Zeitleiste,
ungültige Werte in einem unterstützten Effekt sowie eine unlesbare PDF-,
Ebenenbild-, Untertitel- oder Generatordatei.

Fehlende MKV- und WebM-Quellen stoppen den Import. Andere fehlende Medien können
während des Imports offline bleiben und erscheinen bei der Wiedergabe als
fehlend.
