# Bearbeiten

Erstelle ein Projekt, lege seine Leinwandgröße und Bildrate fest und füge dann Medien zur Zeitleiste hinzu.

## Arbeitsbereich

Die **Vorschau** zeigt den aktuellen Schnitt. Die **Zeitleiste** ordnet die Clips an. Wähle einen Clip aus, um seine Einstellungen im **Inspektor** zu ändern.

## Spuren

| Spur | Inhalt |
| --- | --- |
| Video | Videomaterial, Bilder, Text und generierte Grafiken. Obere Spuren überlagern untere Spuren. |
| Audio | Ton, Aufnahmen und generierte Sprache. |
| Untertitel | Zeitgesteuerte Untertitel, die du rendern oder [separat exportieren](#captions-and-plain-text) kannst. |
| Kommentare | Notizen auf der Zeitleiste, die von Vorschau und Export ausgeschlossen sind. |

## Bearbeitung auf der Zeitleiste

- Ziehe einen Clip, um ihn zu verschieben. Ziehe eine Kante, um ihn zu trimmen.
- Drücke <kbd>S</kbd>, um am Abspielkopf zu teilen, oder <kbd>Q</kbd> für Ripple-Trim.
- Verwende **Gruppieren**, um zusammengehörige Clips gemeinsam zu verschieben, oder **Sequenz falten**, um sie auf der Zeitleiste zu verschachteln.

## Medien und unterstützte Formate

Bewege den Abspielkopf zur gewünschten Startzeit, wähle die Zielspur aus und klicke auf <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="Hinzufügen"> **Hinzufügen** in den Steuerelementen dieser Spur, um <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/document-open-symbolic.svg" alt="Importieren"> **Medien importieren…** oder **Untertitel importieren…** auszuwählen, oder ziehe Dateien direkt auf die Zeitleiste. Wenn mehrere Spuren dieses Typs ausgewählt sind, wird die Datei auf allen eingefügt.

Video- und Audiodateien können nur auf Video- oder Audiospuren importiert werden. WebVTT-Dateien können nur auf Untertitelspuren importiert werden. Bei MKV- und WebM-Importen wird vor dem verlustfreien Remuxen nach MP4 im Verzeichnis der Quelldatei um Bestätigung gebeten. Eine vorhandene MP4-Datei wird niemals überschrieben. Die Zeitleiste verwendet die neue MP4-Datei, und nach einem erfolgreichen Import bietet ein Dialog an, das Original zu behalten oder zu löschen (Behalten ist die Standardeinstellung; bei Abbruch oder Fehler wird es niemals gelöscht).

### Unterstützte Formate

| Typ | Formate |
| --- | --- |
| Videocontainer für die Zeitleiste | MP4 und MOV |
| Videoeingaben, die Remuxing erfordern | MKV und WebM. Shrimply kopiert komprimierte Streams in eine MP4-Datei und fügt diese Datei ein. Der Import schlägt bei inkompatiblen Codecs, Anhängen oder ergänzenden Paketdaten wie VP9-WebM-Transparenz fehl. |
| Video-Codecs | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 und weitere Codecs, die vom FFmpeg-Hardware-Decoder des aktiven GPU-Backends unterstützt werden |
| Kamera-RAW (optionales Add-on) | Blackmagic RAW (`.braw`) und RED (`.r3d`) über [Unfreie Codecs](integrations/nonfree-codecs.md) |
| Bilder und Dokumente | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG und PDF |
| Audio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus und WAV |
| Untertitel | WebVTT |
| Bilder mit Ebenen | PSD und Krita |
| 3D-Inhalte | OBJ, GLB und PLY |
| Externe und prozedurale Szenen | [Blender](integrations/blender.md), [Manim](integrations/manim.md) und [Ebi](#ebi-clips) |

Videowiedergabe und -decodierung erfordern eine unterstützte GPU. Siehe die [Plattformanforderungen](install.md). Informationen zum Konvertieren vorhandener Zeitleisten aus anderen Editoren findest du unter [Importieren](import.md).

### Ebi-Clips

Ziehe eine `.ebi`-Datei auf eine Videospur (die ältere Erweiterung `.sanim` wird ebenfalls akzeptiert). Durch das Speichern des Skripts, eines importierten Moduls oder einer Datendatei wird der Clip aktualisiert. Verlängere den Clip, wenn die Animation länger wird. Werte, die mit [`reflect(...)`](../ebi/variables.md#reflected-inputs) freigegeben werden, erscheinen im Inspektor.

Verwende in der CLI `shrimply ebi get --help` und `shrimply ebi set --help`, um reflektierte Parameter zu prüfen oder zu ändern.

### Medien erstellen und aufnehmen

- **Medien erstellen:** Verwende **Hinzufügen** an einer leeren Stelle auf einer Spur. Neue Elemente enden vor dem nächsten Clip. Sprachsynthese und Videogenerierung erfordern einen [Rechenserver](../compute-server/install.md).
- **Bildschirmaufnahme:** Öffnet auf einer Videospur die Systemauswahl für die Aufnahme und stoppt vor dem nächsten Clip auf dieser Spur.
- **Mikrofon:** Nimmt auf einer Audiospur vom Standard-Eingabegerät auf.

Während der Aufnahme läuft die Wiedergabe weiter, und der aufgenommene Clip beginnt an der ursprünglichen Position des Abspielkopfs.

## Modifikatoren, Keyframes und Übergänge

Modifikatoren werden von oben nach unten ausgeführt. Wähle einen Clip aus, um die verfügbaren Modifikatoren im Inspektor anzuzeigen. Verwende **Modifikatoren einfügen**, um einen kopierten Stapel auf einem anderen Clip wiederzuverwenden.

- **Keyframes und Animation:** Füge einen Keyframe am Abspielkopf hinzu und nutze dann den Keyframe-Graphen, um Timing und Easing anzupassen. Verwende [Eigenschaftsausdrücke](../ebi/expressions.md) für prozedurale Animationen.
- **Wiedergabe:** Verwende **Optionen → Wiedergabe → Bildrate**, um festzulegen, wie oft ein visueller Clip und seine animierten Eigenschaften aktualisiert werden. Wähle **Nativ** für die reguläre Kadenz der Quelle. Die Begrenzung gilt für Vorschau und Export, während der Keyframe-Graph sein Zeitleisten-Timing beibehält. Das Wiedergabe-Panel bietet zudem Geschwindigkeit und Wiederholung, sofern unterstützt.
- **Videomodifikatoren:** Vektormodifikatoren arbeiten auf Pfaden und Rastermodifikatoren arbeiten auf Pixeln. Ein Modifikator, der zwischen beiden konvertiert, ändert, welche Modifikatoren ihm folgen können.
- **Übergänge:** Ziehe von der **oberen linken** oder **oberen rechten** Ecke eines Video- oder Audioclips nach innen, um eine Ein- oder Ausblendung hinzuzufügen, und ziehe den inneren Anfasser, um die Größe anzupassen. Um einen Übergang zwischen Clips hinzuzufügen, klicke auf die **Oberkante des Schnitts**, an dem sich zwei Clips auf derselben Spur berühren (entferne zuerst separate Kantenblenden), ziehe einen der äußeren Anfasser zur Größenanpassung oder klicke darauf, um die Einstellungen im Inspektor zu bearbeiten.

## Exportieren

<span id="export-types"></span>

### Video und Animation

| Video-Codec | Dateitypen | Hardware-Encoder | Transparenz |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux und Windows), VA-API (AMD und Intel unter Linux), VideoToolbox (macOS), MediaCodec (Android) | Nein |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux und Windows) | Nein |
| VP8 | MKV, WebM, AVI | Nur CPU | MKV und WebM |
| VP9 | MP4, MKV, WebM, AVI | Nur CPU | MKV und WebM |
| ProRes | MOV, MKV, AVI | Nur CPU | Profile 4444 und 4444 XQ |
| PNG | MOV, MKV, AVI | Nur CPU | Ja |
| QuickTime Animation | MOV | Nur CPU | Ja |
| FFV1 | MP4, MOV, MKV, AVI | Nur CPU | Ja |
| Animated PNG | APNG | Nur CPU | Ja |
| GIF | GIF | Nur CPU | Hintergrund-Alpha unter 128 |

Die Verfügbarkeit der Encoder hängt von deinem Build und Gerät ab. H.264, H.265 und AV1 verfügen ebenfalls über Software-Encoder. Android kann Software-MediaCodec-Encoder für H.264 und H.265 nutzen, sofern das Gerät diese bereitstellt.

### Audio

| Audio-Codec | Eigenständige Audiodateien | Videocontainer |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | Keine | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | Keine | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16-bit) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

### Untertitel und reiner Text

| Format oder Option | Ausgabe |
| --- | --- |
| **YTT** | YouTube-Styling, Platzierung, Ruby und zeitgesteuerte Spans. |
| **ASS** | Styling, Platzierung, Drehung und zeitgesteuertes Einblenden. Vertikaler Text wird horizontal. |
| **WebVTT** | Hervorhebungen, Ruby, In-Cue-Timing, unterstütztes CSS und Platzierung. Gedrehter Text wird horizontal. |
| **SRT** | Text und Hervorhebungen. Ruby wird zu `base (annotation)`. |
| **TXT** | Untertiteltext mit Zeilenumbrüchen und Leerzeilen zwischen den Untertiteln. |
| **Spuren** | Aktivierte Spuren zusammenführen oder eine Datei pro Spur als `name-track-N.extension` exportieren. Leere Untertitel werden übersprungen. |

<span id="command-line-rendering"></span>
Informationen zum Headless-Rendering im Terminal findest du unter [CLI](cli.md#render-a-project).
