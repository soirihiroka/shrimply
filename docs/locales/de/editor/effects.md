# Modifikatoren

Modifikatoren verändern, wie ein Clip aussieht oder klingt. Wähle einen Clip aus und öffne **Effekt**
im Inspektor, um einen Modifikator hinzuzufügen und seine Einstellungen anzupassen.

## Wie Modifikatoren zusammenwirken

Jeder Modifikator arbeitet auf dem Ergebnis des darüberliegenden. Um einen Hintergrund
für einen Titel zu gestalten, nutze **Farbkorrektur**, um die warmen Töne eines Sonnenuntergangs hervorzuheben,
**Zuschneiden**, um die Sonne einzurahmen, und **Gaußscher Weichzeichner**, um die Details hinter
dem Text weicher zu machen.

![Derselbe Sonnenuntergang in jedem Schritt, von der Rohaufnahme über wärmere Farben und einen quadratischen Zuschnitt bis hin zu einer sanften Unschärfe.](../img/editor-modifier-stages.svg)

Welche Modifikatoren verfügbar sind, hängt vom Clip und den bereits angewendeten Effekten ab.
**Vektorisieren** wandelt ein Bild in Pfade für Vektoreffekte und
[Übergänge](transitions.md#visual-intros-and-outros) um. **Rastern** wandelt
Inhalte wie Formen oder 3D-Szenen in Pixel für Effekte wie Unschärfe um.

Um einen Effekt wiederzuverwenden, wähle **Kopieren** auf seiner Karte und anschließend **Modifikatoren einfügen** auf
dem Zielclip. **Eigenschaften ersetzen** (<kbd>Ctrl+Shift+V</kbd> / <kbd>⌘⇧V</kbd>)
ersetzt alle Eigenschaften und Modifikatoren auf dem Zielclip.

## Integrierte Clip-Karten

Über dem Modifikator-Stapel bieten visuelle Clips feste Karten:

- Wiedergabe steuert die Geschwindigkeit (exakte Brüche; negative Werte spielen rückwärts ab),
  Bildratenbegrenzung (Nativ oder eine benutzerdefinierte Rate für Grafik und
  Keyframes) sowie den Wiederholungsmodus (Wiederholen, Ping-Pong, Halten oder Leer).
- Stabilisierung bietet L1- und MeshFlow-Kamerastabilisierung (deaktiviert, wenn ein
  Videostream mit Alphamaske aktiv ist).
- Compositing steuert Sichtbarkeit, Upsampling, Deckkraft, Mischmodus und eine
  Alphamaske auf Kartenebene.
- Transformation und Bewegungsunschärfe legen Position, Skalierung, Drehung, Ankerpunkt sowie
  Verschlusswinkel, Phase und Sample-Anzahl fest.

Importierte Audioclips starten mit einem Gain-Modifikator bei 0 dB, sofern ein
[importiertes Projekt](interchange.md) keinen anderen Pegel vorgibt. Du kannst ihn wie jeden anderen Modifikator
neu anordnen, deaktivieren oder löschen.

## Render-Caching

Statt eines separaten Proxy-Menüs fügst du an der gewünschten Stelle eines Video-
oder Audio-Stapels einen Cache-Modifikator zum Vorrendern hinzu:

- Füge auf Raster-Videoclips „Cache“ hinzu, wähle eine H.265-Vorlage (Kompakt, Ausgewogen,
  Hoch oder Verlustfrei) und klicke auf **Backen** (bzw. **Neu backen** nach Änderungen weiter oben im Stapel).
- Füge auf Audioclips „Cache“ hinzu, wähle Opus (Kompakt, Ausgewogen, Hoch) oder FLAC
  Verlustfrei und klicke auf **Backen** / **Neu backen**.

## Drei Arten zu maskieren

| Ansatz | Einrichtung | Typischer Einsatz |
| --- | --- | --- |
| Kartenkopf-Maske | Klicke auf das Maskensymbol im Kopf von Compositing (bei Rasterausgabe) oder einer beliebigen Raster-Modifikatorkarte außer Cache. | Deckkraft oder einen einzelnen Effekt (z. B. Weichzeichner oder Farbgrading) auf ein Rechteck, eine Ellipse oder ein Polygon auf der Leinwand mit weicher Kante, Rundung und Invertieren begrenzen. |
| Clip-zu-Clip-Maskenmodifikator | Füge den Raster-Modifikator „Maske“ hinzu und ziehe dessen Schaltfläche **Quelle** aus dem Inspektor auf einen anderen visuellen Clip in der Zeitleiste. | Animierten Text, Formen, Video oder eine Ebi-Szene auf einer anderen Spur als Live-Alpha- oder Luma-Matte nutzen. |
| Segment Anything 2 | Füge Segment Anything 2 (oder Transparente Füllung) hinzu, setze Vordergrund-/Hintergrundpunkte oder einen Rahmen auf der Vorschaufläche und klicke auf **Analysieren**. | Bewegte Motive über Videoframes hinweg über einen [Inferenzserver](../servers/compute-server.md) verfolgen und freistellen. |

## Modifikatorkatalog

| Stufe oder Spur | Modifikatoren |
| --- | --- |
| 3D-Szene (`.obj`) | Boden, Punktlicht, Sonne, 3D-Objekt, 3D-Form, 3D-Text |
| Vektor | Transformation, Deckkraft, Wiederholen, Wackeliger Pfad, Pfadversatz (nur Paint), HSV, Textmaske (nur Text) |
| Raster: Transformation & Grenzen | Transformation, Zuschneiden (Prozent oder Pixel), Eckpunkte verzerren, Texturgrenzen, Sampling, Objektivverzerrung |
| Raster: Farbe & Tonwert | Farbkorrektur, Farbgrading, Kanalmixer, Duoton, Invertieren, Posterisieren, Schwellenwert, Dithering |
| Raster: Unschärfe, Glühen & Schärfen | Gaußscher Weichzeichner, Richtungsunschärfe, Radiale Unschärfe, Zoom-Unschärfe, Schärfen, Glühen, Vignette |
| Raster: Keying, Mattes & Cache | Deckkraft, Chroma-Key, Luma-Key, Maske, Segment Anything 2, Transparente Füllung, Alpha-Kontur, Schlagschatten, Cache |
| Raster: Stilisieren & Verformen | Kuwahara, Mosaik, Halbton, CRT, Rauschen, Chromatische Aberration, Kantenerkennung, Prägen, Erodieren, Fischauge, Strudel, Wölbung, Welle, Spiegeln, Kaleidoskop, Verschiebungsmap |
| Audio | Cache, Gain, Panorama, Tonhöhe, Entrauschen (RNNoise / DeepFilterNet), 3-Band-EQ, Filter, Noise Gate, Stereobreite, Tremolo, Bitcrusher, Chorus, Kompressor, Limiter, Hall, Nahaufnahme, Telefonmikrofon, Echo, Verzerrung, [Stimmenänderung](integrations/local-ai.md#speech-and-voice) |

## Keyframes, Kurven und Ausdrücke

Animierbare Eigenschaften im Inspektor besitzen Schalter für Keyframes und Ausdrücke:

- Der Keyframe-Graph bearbeitet skalare Werte im Modus RawValue, Raum- oder Farbgeschwindigkeit
  im Modus Speed und diskrete Auswahlen im Modus Step, mit 73 Easing-Vorlagen
  (standardmäßig Manim Smooth) sowie Kopieren und Einfügen von Keyframes per <kbd>Ctrl+C</kbd> / <kbd>Ctrl+V</kbd>
  (<kbd>⌘C</kbd> / <kbd>⌘V</kbd>).
- Der Code-Schalter neben einer Eigenschaft wertet einen [Ebi-Ausdruck](../ebi/expressions.md)
  aus dem aktuellen `value` der Eigenschaft aus (etwa `value + sin(t * 4) * 20`) und
  kann unter „Signale“ Signale zwischen Clips weiterleiten.

## Paint-Clips und Werkzeuge

Wenn du einen Paint-Clip auswählst (erstellt über **Hinzufügen → Clip hinzufügen… → Paint**), erscheinen
Vektor-Zeichenwerkzeuge an der linken Leiste des Vorschaufensters:

| Werkzeug | Tastenkürzel | Aktion |
| --- | --- | --- |
| Stift | <kbd>B</kbd> | Vektorstriche zeichnen (<kbd>[</kbd> / <kbd>]</kbd> ändert die Pinselgröße; Farbfelder wählen eine Pinseltextur). |
| Füllen | <kbd>F</kbd> | Geschlossene Bereiche füllen. |
| Radierer | <kbd>E</kbd> | Strichsegmente löschen. |
| Punkte anpassen | <kbd>Ctrl</kbd> halten | Kontrollpunkte vorhandener Striche verformen. |
| Strichtransformation | <kbd>T</kbd> | Ausgewählte Striche verschieben, skalieren oder drehen. |
| Zwiebelhaut | −1 / +1 | Benachbarte Paint-Frames für Frame-für-Frame-Animation überlagern. |
