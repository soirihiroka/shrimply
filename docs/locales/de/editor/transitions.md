# Übergänge

Intros und Outros animieren den Anfang oder das Ende eines einzelnen Clips (auch über unteren
Spuren oder Transparenz). Schnittübergänge verbinden zwei aneinandergrenzende Clips auf derselben
Spur.

![Ziehe eine obere Ecke nach innen für ein Intro oder Outro. Klicke oben auf den Schnitt, um einen Übergang zwischen Clips hinzuzufügen.](../img/editor-transitions.svg)

## Zeitleisten-Griffe und Gesten

Bewege den Zeiger entlang der Oberkante eines Clips. An den
Ecken und dort, wo zwei Clips aufeinandertreffen, erscheint ein Fadenkreuz.

1. Ziehe aus der oberen linken Ecke nach innen für ein Intro oder aus der oberen rechten Ecke
   für ein Outro. Ziehe den Griff, um die Dauer anzupassen.
2. Um einen Schnittübergang hinzuzufügen, klicke oben auf den Schnitt, an dem zwei Clips aneinanderstoßen.
   Entferne zuerst ein eventuell vorhandenes Intro oder Outro an diesem Schnitt. An einem leeren Schnitt ziehst du nach links für
   ein Outro oder nach rechts für ein Intro.
3. Ziehe einen der beiden äußeren Griffe, um den Übergang auf beiden Seiten des
   Schnitts gleichmäßig anzupassen. Ziehe die Oberkante zwischen den Griffen, um den Schnitt zu verschieben.
4. Klicke auf den schattierten Bereich unterhalb der Griffe, um den Übergang im Inspektor zu prüfen.
   Öffne **Quelle** im Inspektor, um eine isolierte A/B-Vorschau abzuspielen (mit A-
   und B-Karten, Strichwiedergabe, Text-Morphing oder Audio-A/B-Pegelanzeigen).
5. Um einen Übergang zu entfernen, ziehe seinen Griff zurück zur Clip-Kante oder zum Schnitt,
   bis die Dauer null erreicht. Drücke nicht <kbd>Delete</kbd>,
   <kbd>Backspace</kbd> oder <kbd>D</kbd>, während ein Übergang ausgewählt ist, da
   Lösch-Tastenkürzel den Clip selbst entfernen.

## Verknüpfte und entkoppelte Bewegungsschnitte

Sechs visuelle Schnittübergänge (Reißschwenk, Crash-Zoom, Drehung, Federnder Schub, Kippen und
Glitch) sind Bewegungsvorlagen mit einem Schalter **Verknüpft** im Inspektor:

- Wenn „Verknüpft“ eingeschaltet ist (Standard), teilen sich ausgehender und eingehender Clip
  passende Bewegung und Kurven.
- Schalte „Verknüpft“ aus, um dem ausgehenden und dem eingehenden Clip unterschiedliche
  Bewegungsvorlagen und Kurven zu geben (z. B. den ausgehenden Clip herausdrehen, während
  der eingehende Clip federnd hereinspringt).
- Solange „Verknüpft“ deaktiviert ist, zeigen die Menüs „Ausgehend“ und „Eingehend“ nur diese sechs
  Bewegungsvorlagen. Aktiviere „Verknüpft“ wieder, um zu Standardblenden wie
  Überblendung oder Wischen zurückzukehren.

## Visuelle Intros und Outros

Intros und Outros sind für alle visuellen Clips verfügbar außer für 3D-Elemente (`OBJ` und
Gaussian Splatting), Untertitel und Kommentare. Jedes Clip-Ende behält seine
eigenen Einstellungen.

| Clips | Verfügbare Arten | Hinweise |
| --- | --- | --- |
| Alle visuellen Clips | Ein-/Ausblenden, Schieben, Schieben + Blenden, Reißbewegung, Fallen, Aufsteigen, Pop, Zoom + Weichzeichner, TV Ein / TV Aus, Kippen, Glitch, Wischen, Iris, Uhrwischen, Zoom, Drehung, Weichzeichner, Verpixeln, Auflösen, Dreiecksfaltung, Origami, Streifenwischen, Raster | Pop und Fallen fügen Feder- oder Rückprallbewegung hinzu; Reißbewegung fügt gerichtete Unschärfe hinzu; Zoom + Weichzeichner wählt einen Fokuspunkt; Raster blendet über Kreise, Quadrate, Rauten oder Sechsecke ein (setze Richtungsstärke auf 0 %, um alle Zellen gleichzeitig zu animieren). |
| Text-Clips | Morph | Animiert zeichen- oder wortweise. |
| Paint-Clips | Zeichnen | Spielt Striche mit Optionen für Strichüberlappung, Längentiming und Füllungsenthüllung ab. |
| Vektor-Clips (Text, Form, Paint, SVG, vektorisiertes Bild) | Schreiben / Rückwärts schreiben, Erzeugen, Facettenaufbau, Verschmelzen, Konturstrom, Sanfte Brechung, Morphologische Auflösung, Lebendige Füllung, Rückwärtsdiffusion / Diffusion | Wähle Sequenzielle oder Gleichzeitige Reihenfolge über die Pfade. |

## Schnittübergänge und Audio-Blenden

| Kategorie | Arten |
| --- | --- |
| Visuell: Standard | Überblendung, Blende über Farbe, Wischen, Morph, Iris, Uhrwischen, Auflösen, Schieben, Drücken, Zoom |
| Visuell: Bewegungsvorlagen | Reißschwenk (Richtung, Bewegungsunschärfe), Crash-Zoom (Stärke), Drehung (Rotation), Federnder Schub (Richtung), Kippen (Perspektive), Glitch (Stärke) |
| Audio: Intro und Outro | Blende mit wählbarer Interpolationskurve |
| Audio: Schnittübergang | Gleiche Leistung oder Linear |
