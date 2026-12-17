# Exportieren

Klicke in der Kopfleiste auf **Exportieren** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>),
um die Zeitleiste als Video-, Animations-, Audio- oder Untertiteldatei zu rendern.

## Bearbeitbare Zeitleisten

Wähle auf dem Desktop unter **Exportieren → Dateityp** ein Zeitleistenformat. Bewahre die Quelldateien zusammen mit der Zeitleiste auf und verknüpfe sie nach dem Verschieben erneut.

Exportiert Schnitte und Verweise auf lokale Medien. Effekte, Titel, Untertitel und verschachtelte Sequenzen entfallen.

- **Final Cut Pro 7 XML** (`.xml`) — Adobe Premiere Pro, DaVinci Resolve
- **Final Cut Pro XML** (`.fcpxml`) — Final Cut Pro
- **OpenTimelineIO** (`.otio`) — DaVinci Resolve, Kdenlive
- **CMX 3600 EDL** (`.edl`) — Nur Bildschnitte. Aktiviere eine einzelne Videospur. Ton und Effekte entfallen.

<span id="export-types"></span>

## Video und Animation

Alle Video-Codecs außer GIF, Animated PNG, PNG, QuickTime Animation und FFV1
erfordern gerade Leinwandbreite und -höhe (durch 2 teilbar).

| Video-Codec | Container | Hardware-Encoder | Transparenz |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux und Windows), VA-API (AMD und Intel unter Linux), VideoToolbox (macOS), MediaCodec (Android), WebCodecs (Web) | Nein |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux und Windows), WebCodecs (Web) | Nein |
| VP8 | MKV, WebM, AVI | CPU (plus WebCodecs, wo unterstützt) | MKV und WebM (Desktop) |
| VP9 | MP4, MKV, WebM, AVI | CPU (plus WebCodecs, wo unterstützt) | MKV und WebM (Desktop) |
| ProRes | MOV, MKV, AVI | Nur CPU | Profile 4444 und 4444 XQ |
| PNG | MOV, MKV, AVI | Nur CPU | Ja |
| QuickTime Animation | MOV | Nur CPU | Ja |
| FFV1 | MP4, MOV, MKV, AVI | Nur CPU | Ja |
| Animated PNG | APNG | Nur CPU | Ja |
| GIF | GIF | Nur CPU | Hintergrund-Alpha unter `128` |

H.264, H.265 und AV1 enthalten auf dem Desktop außerdem CPU-Fallback-Encoder, und
Android kann auf Software-MediaCodec-Encoder zurückgreifen, wenn das Gerät diese
bereitstellt. Im [Web-Editor](web.md) prüft der Exportdialog vor dem Codieren
Auflösung und Bildrate gegen die WebCodecs-Fähigkeiten des Browsers.

### Einzelbild-Export

Um ein Standbild als PNG am aktuellen Abspielkopf zu erfassen, ohne den
Exportdialog zu öffnen, klicke mit der rechten Maustaste auf einen Videoclip oder
eine Videospur in der Zeitleiste und wähle **Frame kopieren** oder **Frame
speichern…**.

## Audio

Um ausgewählte Audioclips direkt zu exportieren, klicke sie auf der Zeitleiste
mit der rechten Maustaste an und wähle **Audio exportieren…**, oder wähle ein
reines Audioformat im Hauptdialog **Exportieren**:

| Audio-Codec | Eigenständige Audiodateien | Videocontainer |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | Keine | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | Keine | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16-bit) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

## Untertitel und reiner Text

Videocontainer können Untertitel-Streams direkt einbetten (`MOV_TEXT` in MP4/MOV,
`WebVTT` in WebM, `SubRip` in MKV), oder du kannst eigenständige Untertiteldateien
exportieren:

| Format oder Option | Ausgabe |
| --- | --- |
| YTT | YouTube-Styling, Platzierung, Ruby-Annotationen und zeitgesteuerte Spans. |
| ASS | Styling, Platzierung, Drehung und zeitgesteuertes Einblenden (vertikaler Text wird horizontal). |
| WebVTT | Hervorhebungen, Ruby, In-Cue-Timing, unterstütztes CSS und Platzierung (gedrehter Text wird horizontal). |
| SRT | Text und Hervorhebungen (Ruby wird zu `base (annotation)`). |
| TXT | Reiner Text mit Zeilenumbrüchen und Leerzeilen zwischen den Cues. |
| Spuren | Aktivierte Spuren in einer Datei zusammenführen oder `name-track-N.ext` pro Spur exportieren (leere Cues werden übersprungen). |

<span id="command-line-rendering"></span>
Informationen zum Headless-Rendering im Terminal findest du unter [CLI](cli.md#render-a-project).
