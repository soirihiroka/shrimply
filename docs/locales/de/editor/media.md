# Medien

## Dateien hinzufügen und unterstützte Formate

Ziehe Dateien auf die [Zeitleiste](timeline.md) oder in die Medienablage, oder
wähle eine Spur aus und wähle **Hinzufügen → Medien importieren…** (bzw.
**Untertitel importieren…** auf einer Untertitelspur). Video- und Audiodateien
kommen auf Video- oder Audiospuren; WebVTT-Dateien kommen auf Untertitelspuren.

### Medienlinks einfügen

Füge auf dem Desktop einen Link in die Zeitleiste ein und wähle **Text einfügen** oder **Medien einfügen**. Die Quelldatei behält ihre Quell-URL. Für YouTube und X wird das lokal installierte [yt-dlp](https://github.com/yt-dlp/yt-dlp#update) verwendet. Aktualisiere es über deine Paketverwaltung. Wähle bei Pixabay-Seiten den Download im Browser aus.

### MKV- und WebM-Remuxing

Beim Öffnen einer `.mkv`- oder `.webm`-Datei wirst du vor dem verlustfreien
Kopieren der Streams in eine neue `.mp4`-Datei im selben Ordner um Bestätigung
gebeten (vorhandene `.mp4`-Dateien werden niemals überschrieben). Nach dem
Einfügen bietet ein Dialog an, die Originaldatei zu behalten oder zu löschen;
Behalten ist die Standardeinstellung, und bei Abbruch oder Fehler wird sie
niemals gelöscht. Dateien mit inkompatiblen Codecs, Anhängen oder
VP9-Alpha-Paketen können nicht remuxt werden.

### Unterstützte Formate

| Kategorie | Formate |
| --- | --- |
| Videocontainer für die Zeitleiste | MP4 und MOV |
| Remuxte Videoeingaben | MKV und WebM (beim Import verlustfrei in MP4 kopiert) |
| Video-Codecs | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 und Codecs, die vom FFmpeg-Hardware-Decoder deines GPU-Backends unterstützt werden |
| Kamera-RAW (Desktop-Add-on) | RED R3D (`.r3d`) und Blackmagic RAW (`.braw`) über [Unfreie Codecs](integrations/nonfree-codecs.md) |
| Bilder und Dokumente | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG und PDF |
| Mehrschichtige Grafiken | Photoshop (`.psd`) und Krita (`.kra`, statisch oder animiert) |
| Audio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus und WAV |
| Untertitel | WebVTT (`.vtt`) |
| 3D-Inhalte | OBJ, GLB, PLY und 3D Gaussian Splatting |
| Prozedurale und externe Szenen | [Ebi](#ebi-clips) (`.ebi` / `.sanim`), [Blender](integrations/blender.md) (`.blend`) und [Manim](integrations/manim.md) (`.py`) |

Informationen zum Konvertieren von Projekten aus anderen Videoeditoren findest du
unter [Importieren](import.md). Für generierte Sprach-, Video- und Audioclips
siehe [Lokale KI](integrations/local-ai.md) und [Google AI](integrations/google-ai.md).

## Krita und Bilder mit Ebenen

PSD- und `.kra`-Clips stellen im Inspektor einzelne Schalter für die
Ebenensichtbarkeit bereit. Animierte `.kra`-Dateien verwenden die in Krita
gespeicherte Bildrate und den Wiedergabebereich einschließlich des letzten
Frames:

- Öffne **Krita → Modus** im Inspektor, um zwischen **Video** (spielt
  Cel-Zeichnungen, Deckkraft-Keyframes und animierte Freie-Transformation-Masken
  ab) und **Einzelbild** (friert das beim Speichern der Datei aktive Bild samt
  Transformationsmaske ein und behält Cliplänge sowie Ebenenschalter bei) zu
  wechseln.
- Krita-Audioverknüpfungen werden ignoriert (importiere Audiodateien separat auf
  eine Audiospur). Warp-, Käfig-, Verflüssigen- und Gittermasken werden nicht
  unterstützt.

## Ebi-Clips

Ziehe eine `.ebi`-Datei auf eine Videospur oder erstelle ein eingebettetes Skript
über **Medienablage → + → Neue Ebi-Datei** (ältere `.sanim`-Dateien funktionieren
ebenfalls). Das Speichern des Skripts, eines importierten Moduls oder einer
Datendatei lädt den Clip automatisch neu:

- Mit [`reflect(...)`](../ebi/variables.md#reflected-inputs) deklarierte Werte
  erscheinen als Inspektor-Steuerelemente unter „Effekt“, und `export`- /
  `sig`-Werte verbinden Clips unter „Signals“ (oder über `shrimply ebi get` und
  `shrimply ebi set`).
- Wechsle im Inspektor zu **Quelle**, um das Skript zu bearbeiten (und schalte
  **Vorschau** um, um die isolierte Szene abzuspielen), oder öffne
  [Scopes](index.md#scopes-and-audio-monitor), um den Live-Ebi-Elementbaum zu
  inspizieren und Elemente auf der Leinwand auszuwählen.
- Benannte [`wait_until("cue", at=...)`](../ebi/animation.md#sync-with-narration)-Cues
  erscheinen am unteren Rand des Clips. Ziehe eine Cue-Markierung horizontal auf
  der Zeitleiste (oder bearbeite ihren Zeitstempel im Inspektor), um Pausen auf
  die Erzählung abzustimmen, ohne spätere Cues zu verschieben.

## 3D-Inhalte

Importiere `.obj`-, `.glb`-, `.ply`- oder 3D-Gaussian-Splatting-Dateien auf eine
Videospur, oder erstelle eine leere Szene über **Hinzufügen → Clip hinzufügen… →
3D-Szene**. Füge in `.obj`-Szenen Lichter, Bodenebenen und 3D-Grundkörper über
[3D-Szenen-Modifikatoren](effects.md#modifier-catalog) hinzu. Um die 3D-Kamera an
Realaufnahmen auf einer anderen Spur anzugleichen, siehe
[3D-Kameratracking](integrations/local-ai.md#segmentation-tracking-and-ocr).

## Untertitel

Füge eine Untertitelspur hinzu und ziehe eine `.vtt`-Datei hinein (**Hinzufügen →
Untertitel importieren…**), erstelle Cues manuell oder transkribiere eine
Audiospur mit [Spracherkennung über lokale KI](integrations/local-ai.md#speech-and-voice):

- Wähle einen Untertitel-Clip aus, um Text und Schreibrichtung (Horizontal,
  Vertikal RTL, Vertikal LTR, Gedreht LTR, Gedreht RTL) unter **Text** zu
  bearbeiten.
- Aktiviere clip-spezifische Layout- und Darstellungsüberschreibungen
  (Schriftart, Skalierung, Text-/Hintergrundfarben und Kantenstil) unter
  **Effekt**.
- Lege projektweite Schriftgröße und Hintergrund für Untertitel unter
  **Einstellungen → Erscheinungsbild**, Sprach-Tags für Spuren unter **Spur** und
  Optionen für die Untertitelausgabe unter
  [Exportieren](export.md#captions-and-plain-text) fest.
