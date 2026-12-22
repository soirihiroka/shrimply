# Lokale KI

Shrimply läuft lokal, ohne dass KI-Dienste aktiviert sind. Optionale Werkzeuge
für Sprache, Generierung, Segmentierung, Kameratracking und OCR laufen auf einem
selbst gehosteten [Rechenserver](../../servers/compute-server.md). Für
Cloud-basierte Video- und Audiogenerierung ohne eigenen GPU-Server siehe
[Google AI](google-ai.md).

## Einen Inferenzserver verbinden

Starte einen [Rechenserver](../../servers/compute-server.md), füge seine URL
(z. B. `http://127.0.0.1:27487`) unter **Einstellungen → Server →
Inferenzserver** hinzu und wähle dann unter **Compute** das aktive Gerät aus.

## Sprache und Stimme

| Werkzeug | Verwendung | Backend |
| --- | --- | --- |
| Transkribieren | Klicke mit der rechten Maustaste auf einen Audioclip oder eine Audiospur auf der Zeitleiste und wähle **Transkribieren**, um zeitgesteuerte [Untertitel](../media.md#captions) zu erzeugen. | Inferenzserver (CUDA oder CPU) |
| Text zu Sprache | Wähle auf einer Audiospur **Hinzufügen → Clip hinzufügen… → Text zu Sprache**, wähle unter Effekt ein Modell sowie optional einen Referenzclip aus und klicke auf **Generieren**. | Inferenzserver (CUDA oder CPU) |
| Sprache generieren | Wähle Untertitel-Clips aus (oder klicke mit der rechten Maustaste auf eine Untertitelspur) und wähle **Sprache generieren**, um Audio passend zur Dauer jedes Untertitels zu synthetisieren. | Inferenzserver (CUDA oder CPU) |
| Stimmänderung | Füge einem Audioclip den Audio-[Modifikator](../effects.md#modifier-catalog) Stimmänderung hinzu und wähle ein Pneuma-Stimmmodell aus. | Inferenzserver (CUDA oder CPU) |

## Video- und Audiogenerierung

Wähle auf einer Video- oder Audiospur **Hinzufügen → Clip hinzufügen… →
Videogenerierung** oder **Audiogenerierung**. Wähle im Tab „Effekt“ des
Inspektors ein Inferenzserver-Modell (CUDA), gib deinen Prompt und eventuelle
Referenz-Medienclips ein und klicke auf **Generieren** (**Neu generieren**
ersetzt den erzeugten Clip).

## Segmentierung, Tracking und OCR

| Werkzeug | Verwendung | Backend |
| --- | --- | --- |
| Segment Anything 2 | Füge den Raster-[Modifikator](../effects.md#three-ways-to-mask) Segment Anything 2 (oder Transparente Füllung) hinzu, platziere Vordergrund-/Hintergrundpunkte oder ein Rechteck auf der Vorschaufläche und klicke auf **Analysieren**. | Inferenzserver (CUDA oder CPU) |
| 3D-Kameratracking | Ändere bei einer [3D-Szene, einer `.obj`-Datei oder einem Gaussian-Splatting-Clip](../media.md#3d-content) die **Kameraquelle** von Benutzerdefiniert auf eine visuelle Spur, wähle COLMAP oder VGGT-SLAM und klicke auf **Analysieren**. | Inferenzserver (COLMAP: CUDA/CPU; VGGT-SLAM: CUDA) |
| Textauswahl in der Vorschau | Pausiere die Wiedergabe, klicke auf Textauswahl in der [linken Werkzeugleiste der Vorschau](../index.md#preview-tool-rail) und ziehe über Text im Videobild, um ihn zu kopieren (<kbd>Strg+C</kbd> / <kbd>⌘C</kbd>). | Inferenzserver (CUDA oder CPU) |
