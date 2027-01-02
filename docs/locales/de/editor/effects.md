# Modifikatoren

Modifikatoren verändern, wie ein Clip aussieht oder klingt. Wähle einen Clip aus und öffne **Effekt**
im Inspektor, um einen Modifikator hinzuzufügen und seine Einstellungen anzupassen.

## Wie Modifikatoren zusammenwirken

Jeder Modifikator arbeitet auf dem Ergebnis des darüberliegenden. Um einen Hintergrund
für einen Titel zu gestalten, nutze **Farbkorrektur**, um die warmen Töne eines Sonnenuntergangs hervorzuheben,
**Zuschnitt**, um die Sonne einzurahmen, und **Gaußsche Unschärfe**, um die Details hinter
dem Text weicher zu machen.

![Derselbe Sonnenuntergang in jedem Schritt, von der Rohaufnahme über wärmere Farben und einen quadratischen Zuschnitt bis hin zu einer sanften Unschärfe.](../img/editor-modifier-stages.svg)

Die verfügbaren Modifikatoren hängen vom Clip und den bereits angewendeten Effekten ab. **Vektorisieren** wandelt ein Bild in Pfade für Vektoreffekte und [Übergänge](transitions.md#visual-intros-and-outros) um. Du kannst **Gaußsche Unschärfe**, **Invertieren** und andere Pixeleffekte direkt auf Text und Formen anwenden. Die Quelle bleibt bearbeitbar. Platziere Pfadeffekte wie **Wackeliger Pfad** vor dem ersten Pixeleffekt. Durch Verschieben von **Transformieren** vor oder hinter einen Weichzeichner steuerst du, ob die scharfe Zeichnung oder das weichgezeichnete Ergebnis skaliert wird.

Verwende **Rastern**, wenn du das Abtastraster selbst festlegen möchtest. Dies funktioniert auch bei Bildern und Videos. Stelle die beiden **Größe**-Werte unabhängig voneinander ein. Auf einem 1920 × 1080-Canvas ergibt ein 320 × 270-Raster mit **Nächster Nachbar**-Upsampling beispielsweise ein 6 × 4-Rechteck pro Sample. Verwende **Verpixeln** für direkte Blockgrößen-Steuerung.

**Pixel-Seitenverhältnis** zeigt die Breite eines Samples geteilt durch seine Höhe an dieser Stelle im Stapel an. Eine Änderung passt die horizontale Skalierung des nächsten **Transformieren**-Modifikators an und fügt bei Bedarf ein zentriertes Transformieren hinzu. Durch Ändern dieser Skalierung oder des Abtastrasters wird das Verhältnis aktualisiert. Es wird kein separater Streckungswert gespeichert. Bei einer gescherten, maskierten oder ausdrucksgesteuerten Transformation bearbeite die Transformation direkt.

Um einen Effekt wiederzuverwenden, wähle **Kopieren** auf seiner Karte und anschließend **Modifikatoren einfügen** auf dem Ziel-Clip. **Eigenschaften ersetzen** (<kbd>Ctrl+Shift+V</kbd> / <kbd>⌘⇧V</kbd>) ersetzt alle Eigenschaften und Modifikatoren des Ziel-Clips.

**Eine Inochi2D-Puppe per Video animieren**

1. Starte einen Compute-Server. Das Face-Capture nutzt PyTorch auf dem ausgewählten Gerät und bevorzugt eine CUDA-GPU, sofern verfügbar. Für einen lokalen Entwicklungsserver führe `make dev-compute-server` aus. Bei der ersten Einrichtung werden die Gewichte heruntergeladen und verifiziert. Das Server-Image enthält sie bereits für die Offline-Nutzung.
2. Wähle im Desktop-Editor ein Video aus und füge **Inochi2D** als ersten aktivierten Modifikator hinzu. Wähle **Capture-Server**, bevor du ein Modell auswählst. Standardmäßig läuft er auf localhost. Ein entfernter Server empfängt skalierte JPEG-Frames des Videos, einschließlich des Hintergrunds. Verwende nur einen Server, dem du vertraust.
3. Wähle unter **Modell** eine `.inp`- oder `.inx`-Datei aus. Die Puppe ersetzt das Videobild. Deaktiviere den Modifikator, um wieder das Original zu sehen.

Das am stärksten erkannte Gesicht in jedem Frame steuert passende Kopf-, Augen-, Brauen- und Mundparameter. Konventionelle Namen wie `Head:: Yaw-Pitch`, `Eye:: Left:: Blink` und `Mouth:: Shape` funktionieren automatisch. Passe mit **Ausdrucksstärke** die Bewegung an und setze Keyframes für **Physik**, um Sekundärbewegungen freizugeben oder neu zu starten.

Die Puppe besitzt eine eigene Transformation. Die Position ist ein Versatz von der Canvas-Mitte. Beim Skalieren wird das Mesh in Ausgabeauflösung neu gezeichnet. Feine Details hängen weiterhin von den Texturen des Modells ab.

Die Vorschau kann während Capture und Simulation die Ruhepose oder den zuletzt berechneten Frame anzeigen. Der Editor speichert Gesichtsbewegungen lokal zwischen, um sie für verschiedene Puppen wiederzuverwenden. Das Neupositionieren der Puppe lässt Capture und Simulation unberührt. Der Export wartet auf die angeforderte Pose. Schlägt das erste Capture fehl, prüfe Server und Modell und deaktiviere und aktiviere den Modifikator anschließend erneut.

Übergib das Modell in der [CLI](cli.md) beim Hinzufügen des Modifikators. Ersetze Projekt, Clip-ID und Dateipfad durch deine eigenen Werte. Entferne `--dry-run`, um die Änderung anzuwenden.

```sh
shrimply --project shot.shrimplydb clips add-modifier --item-id "$CLIP_ID" --modifier Inochi2D --index 0 --model /path/to/avatar.inx --dry-run
```

Für direkte Kontrolle über einzelne Rig-Parameter und Physik-Treiber siehe [Inochi2D in Ebi](../ebi/elements/media.md).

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

### Audio-Ducking

Wähle für den Audioclip unter **Wiedergabe** die **Rolle** (bei Generatoren und Keyboards unter **Ausgabe**). Setze Sprache auf **Vordergrund** und Musik auf **Hintergrund**. Sobald der Vordergrund hörbar ist, wird der Hintergrund bei Wiedergabe und Export um 12 dB leiser. In kurzen Pausen bleibt er leise, in längeren wird er allmählich wieder lauter.

Musik mit Künstlerangabe und entweder Cover oder Album und Titelnummer wird als Hintergrund importiert. Aufnahmen, als Sprache gekennzeichnete Dateien und Dateien mit unvollständigen Angaben starten im Vordergrund. Die Rolle ist jederzeit änderbar.

## Render-Caching

Statt eines separaten Proxy-Menüs fügst du an der gewünschten Stelle eines Video-
oder Audio-Stapels einen Cache-Modifikator zum Vorrendern hinzu:

- Füge auf Raster-Videoclips „Cache“ hinzu, wähle eine H.265-Vorlage (Kompakt, Ausgewogen,
  Hoch oder Verlustfrei) und klicke auf **Vorberechnen** (bzw. **Neu berechnen** nach Änderungen weiter oben im Stapel).
- Füge auf Audioclips „Cache“ hinzu, wähle Opus (Kompakt, Ausgewogen, Hoch) oder FLAC
  Verlustfrei und klicke auf **Vorberechnen** / **Neu berechnen**.

## Drei Arten zu maskieren

| Ansatz | Einrichtung | Typischer Einsatz |
| --- | --- | --- |
| Kartenkopf-Maske | Klicke auf das Maskensymbol im Kopf von Compositing (bei Rasterausgabe) oder einer beliebigen Raster-Modifikatorkarte außer Cache. | Deckkraft oder einen einzelnen Effekt (z. B. Weichzeichner oder Farbgrading) auf ein Rechteck, eine Ellipse oder ein Polygon auf der Leinwand mit weicher Kante, Rundung und Invertieren begrenzen. |
| Clip-zu-Clip-Maskenmodifikator | Füge den Raster-Modifikator „Maske“ hinzu und ziehe dessen Schaltfläche **Quelle** aus dem Inspektor auf einen anderen visuellen Clip in der Zeitleiste. | Animierten Text, Formen, Video oder eine Ebi-Szene auf einer anderen Spur als Live-Alpha- oder Luma-Matte nutzen. |
| Segment Anything 2 | Füge Segment Anything 2 (oder Transparente Füllung) hinzu, setze Vordergrund-/Hintergrundpunkte oder einen Rahmen auf der Vorschaufläche und klicke auf **Analysieren**. | Bewegte Motive über Videoframes hinweg über einen [Inferenzserver](../servers/compute-server.md) verfolgen und freistellen. |

## Modifikatorkatalog

| Phase oder Spur | Modifikatoren |
| --- | --- |
| 3D-Szene (`.obj`) | Boden, Punktlicht, Sonne, 3D-Objekt, 3D-Form, 3D-Text |
| Vektor | Transformieren, Deckkraft, Wiederholen, Wackeliger Pfad, Pfadversatz (nur Zeichnen), HSV, Textmaske (nur Text) |
| Raster: Transformation & Grenzen | Transformieren, Zuschneiden (Prozent oder Pixel), Eckpunkte, Texturgrenzen, Abtastung, Objektivverzerrung, Kamerawackeln |
| Raster: Farbe & Tonwert | Farbkorrektur, Color Grading, Farbkurven, Farbraum-Transformation, LUT, Kanalmixer, Duoton, Invertieren, Tontrennung, Schwellenwert, Dithering |
| Raster: Weichzeichnen, Leuchten & Schärfen | Gaußscher Weichzeichner, Gerichteter Weichzeichner, Radialer Weichzeichner, Zoom-Weichzeichner, Bokeh-Weichzeichner, Tilt-Shift, Schärfen, Leuchten, Vignette |
| Raster: Beleuchtung | Blendenfleck, Anamorphotische Streifen, Sternenglanz, Halation, Lichtstrahlen, Light Leaks, Lichtstreifen |
| Raster: Zeit & Rauschunterdrückung | Echo, Zeitversatz, Video-Entrauschen |
| Raster: Keying, Masken & Cache | Deckkraft, Chroma-Key, Luma-Key, Maske, Segment Anything 2, Transparenter Hintergrund, Alpha-Kontur, Schlagschatten, Cache |
| Raster: Stilisieren & Verzerren | Kuwahara, Mosaik, Punkte, Halbton, CRT, Rauschen, Chromatische Aberration, Kantenerkennung, Prägen, Erodieren, Fischauge, Strudel, Wölbung, Welle, Spiegeln, Kaleidoskop, Verschiebungs-Map, Turbulente Verschiebung, Glitch |
| Audio | Cache, Verstärkung, Panorama, Tonhöhe, Entrauschen (RNNoise / DeepFilterNet), 3-Band-EQ, Filter, Noise Gate, Stereobreite, Tremolo, Bitcrusher, Chorus, Kompressor, Limiter, Hall, Nahaufnahme, Telefonmikrofon, Echo, Verzerrung, [Stimmenänderung](integrations/local-ai.md#speech-and-voice) |

Für einen Speed-Zoom mit farbigen Rändern füge **Zoom-Unschärfe** hinzu und erhöhe **Farbtrennung**. Verschiebe **Mitte** auf den Punkt, der scharf bleiben soll. Um Reflexionen einer Lichtquelle hinzuzufügen, platziere **Blendenfleck** darüber. **Anamorphotische Lichtstreifen** und **Sternstrahlen** greifen helle Bereiche im Clip auf. Erhöhe **Schwelle**, um die hellsten Spitzlichter zu isolieren.

Wähle in **Farbkurven** einen Kanal und ziehe die Punkte vertikal. RGB und die einzelnen Farbkanäle haben fünf feste Eingangspegel. Die drei Farbtonkurven haben sechs Punkte rund um den Farbkreis. Jeder Kanal behält seine Änderungen, wenn du zu einem anderen wechselst. Animiere einzelne Punkte oder nutze **Mischen**, um die gesamte Korrektur ein- oder auszublenden.

Um **Verschiebungsmatrix** mit einem anderen Clip zu steuern, ziehe **Quelle** auf diesen Clip in der Zeitleiste. Rot steuert die horizontale Verschiebung und Grün die vertikale Verschiebung. Mittelgraue und transparente Bereiche lassen das Bild unverändert. **Phase** dreht die Verschiebungsrichtung. Lösche die Quelle, um zur prozeduralen Map zurückzukehren.

Drei Modifikatoren nutzen frühere Frames desselben Clips, einschließlich der darüber liegenden Effekte im Stapel. Am Anfang eines Clips verwenden sie nur die verfügbaren Frames.

- **Echo** mischt frühere Kopien des Clips ein. Stelle **Bildabstand** für den Abstand zwischen Kopien und **Abklingen** für das Tempo des Verblassens ein.
- **Zeitversatz** streicht über das Bild hinweg durch frühere Frames. **Winkel** steuert die Richtung und **Frames** begrenzt die Verzögerung.
- **Videorauschen reduzieren** richtet bis zu vier frühere Frames aus und glättet benachbarte Pixel innerhalb jedes Frames. Verringere **Schwelle**, um mehr Details zu erhalten. Setze **Zeitliche Stärke** auf null für rein räumliche Filterung. Der Desktop-Renderer verwendet optischen Fluss. Der Browser sucht nach Bewegungen innerhalb eines Pixels.

Jeder zusätzliche Frame benötigt Speicher. Überschreitet ein Stapel das Budget des Renderers, reduziere **Frames** oder **Kopien** oder berechne frühere Effekte mit **Cache** vor.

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

Wenn du einen Paint-Clip auswählst (erstellt über **Hinzufügen → Clip hinzufügen… → Malen**), erscheinen
Vektor-Zeichenwerkzeuge an der linken Leiste des Vorschaufensters:

| Werkzeug | Tastenkürzel | Aktion |
| --- | --- | --- |
| Stift | <kbd>B</kbd> | Vektorstriche zeichnen (<kbd>[</kbd> / <kbd>]</kbd> ändert die Pinselgröße; Farbfelder wählen eine Pinseltextur). |
| Füllen | <kbd>F</kbd> | Geschlossene Bereiche füllen. |
| Radierer | <kbd>E</kbd> | Strichsegmente löschen. |
| Punkte anpassen | <kbd>Ctrl</kbd> halten | Kontrollpunkte vorhandener Striche verformen. |
| Strichtransformation | <kbd>T</kbd> | Ausgewählte Striche verschieben, skalieren oder drehen. |
| Zwiebelhaut | −1 / +1 | Benachbarte Paint-Frames für Frame-für-Frame-Animation überlagern. |
