# Medien

## Dateien hinzufügen und unterstützte Formate

Ziehe Dateien auf die [Zeitleiste](timeline.md) oder in die Medienablage, oder
wähle eine Spur aus und wähle **Hinzufügen → Medien importieren…** (bzw.
**Untertitel importieren…** auf einer Untertitelspur). Video- und Audiodateien
kommen auf Video- oder Audiospuren; WebVTT-Dateien kommen auf Untertitelspuren.

### Medienlinks einfügen

Füge auf dem Desktop einen YouTube- oder X-(Twitter)-Videolink oder einen direkten Pixabay-Dateilink in die Zeitleiste ein. **Text einfügen** fügt den Originaltext am Abspielkopf ein. **Medien einfügen** importiert eine Datei an dieser Position und speichert den öffentlichen Link unter **Quell-URL** in der Medienablage. Geteilte Projekte laden die importierte Datei über die normale Synchronisierung hoch.

- **YouTube und X** verwenden die [yt-dlp-Programmdatei](https://github.com/yt-dlp/yt-dlp#installation) in deinem PATH. Um eine bestimmte Installation zu verwenden, gib ihren absoluten Pfad unter **Einstellungen → Integrationen → yt-dlp** ein. Flatpak nutzt die Host-Installation. Installiere FFmpeg, um Audio und Video zusammenzuführen. Für volle YouTube-Unterstützung installiere [yt-dlp-ejs und eine unterstützte Laufzeitumgebung](https://github.com/yt-dlp/yt-dlp/wiki/EJS) wie Deno oder Node.js. Offizielle yt-dlp-Binärdateien enthalten yt-dlp-ejs bereits. Shrimply ignoriert persönliche yt-dlp-Konfigurationsdateien und importiert ein einzelnes aufgezeichnetes Video.
- **Pixabay** unterstützt direkte Mediendateien auf `cdn.pixabay.com` sowie Download-Links unter `pixabay.com/get/`. Pixabay-Artikelseiten können nicht als Medien importiert werden.

Shrimply startet das installierte yt-dlp bei jedem Einfügen von YouTube- oder X-Medien. Wenn sich eine Website ändert, [aktualisiere yt-dlp](https://github.com/yt-dlp/yt-dlp#update) über den Paketmanager, mit dem du es installiert hast, oder führe bei einer offiziellen eigenständigen Binärdatei `yt-dlp -U` aus. Du kannst dieselbe Shrimply-Version weiterverwenden.

### MKV- und WebM-Remuxing

Du kannst MKV- und WebM-Dateien direkt zur Zeitleiste hinzufügen. Wenn du eine [Zeitleiste aus einem anderen Editor importierst](interchange.md), kopiert Shrimply die Streams in eine kompatible MP4- oder MKV-Datei. Das Original bleibt unverändert. Würde beim Kopieren eine Spur, ein Alphakanal oder ergänzende Paketdaten verloren gehen, bricht der Import ab.

### Unterstützte Formate

| Kategorie | Formate |
| --- | --- |
| Videocontainer für die Zeitleiste | MP4, MOV, MKV, WebM |
| Video-Codecs | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 und Codecs, die vom FFmpeg-Hardware-Decoder deines GPU-Backends unterstützt werden |
| Kamera-RAW (Desktop-Add-on) | RED R3D (`.r3d`) und Blackmagic RAW (`.braw`) über [Unfreie Codecs](integrations/nonfree-codecs.md) |
| Bilder und Dokumente | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG und PDF |
| Mehrschichtige Grafiken | Photoshop (`.psd`) und Krita (`.kra`, statisch oder animiert) |
| Audio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus und WAV |
| Untertitel | WebVTT (`.vtt`) |
| 3D-Inhalte | OBJ, GLB, PLY und 3D Gaussian Splatting |
| Prozedurale und externe Szenen | [Ebi](#ebi-clips) (`.ebi` / `.sanim`), [Blender](integrations/blender.md) (`.blend`) und [Manim](integrations/manim.md) (`.py`) |

Informationen zum Konvertieren von Projekten aus anderen Videoeditoren findest du
unter [Importieren](interchange.md). Für generierte Sprach-, Video- und Audioclips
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

Importiere `.obj`-, `.glb`-, `.ply`- oder 3D-Gaussian-Splatting-Dateien auf eine Videospur oder erstelle eine leere Szene mit **Hinzufügen → Clip hinzufügen… → 3D-Szene**. Füge bei `.obj`-Szenen Lichter, Bodenebenen und 3D-Grundkörper über [3D-Szenen-Modifikatoren](effects.md#modifier-catalog) hinzu. Wie du die 3D-Kamera an Realfilm auf einer anderen Spur anpasst, erfährst du unter [3D-Kameratracking](integrations/local-ai.md#segmentation-tracking-and-ocr).

Wähle einen 3D-Szenen-Clip aus und öffne **Renderstil → Szenenrenderer**, um festzulegen, wie Shrimply die Szene in Vorschau und Export darstellt. **Raytracing** ist die Standardeinstellung. Es unterstützt alle Kameratypen, Umgebungsbeleuchtung, Bodenebenen, Schatten, Reflexionen sowie die PBR-, Toon- und Tiefen-Shader.

Wähle bei einer perspektivischen oder orthografischen Kamera **Rasterung** für tiefengeprüfte Meshes, 3D-Formen und 3D-Text. Dieser Modus verwendet diffuse Beleuchtung, Vertex-Farben und Basisfarbtexturen. Bei einer getrackten Kamera muss die Projektion über den gesamten Clip hinweg perspektivisch bleiben. Wechsle zurück zu **Raytracing**, um die gespeicherten Raytracing-Einstellungen wiederherzustellen.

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
