# Arbeitsbereich

Erstelle ein Projekt, lege Leinwandabmessungen und Bildrate fest und arbeite in
vier Bereichen: dem Inspektor links, der Vorschau in der Mitte, den Scopes
rechts und der Zeitleiste unten.

![Shrimply-Arbeitsbereich mit dem Zeitleisten-Menü links vom Zeitlineal und dem Audiomonitor rechts](../img/editor-workspace-scopes.svg)

## Steuerelemente in der Kopfleiste

- Schalte den linken Inspektor (<kbd>Ctrl+1</kbd> / <kbd>⌘1</kbd>), die untere
  Zeitleiste (<kbd>Ctrl+2</kbd> / <kbd>⌘2</kbd>) und den rechten Scopes-Bereich
  über die drei Bereichsschaltflächen in der Kopfleiste um.
- Klicke auf den Projektnamen zum Umbenennen, auf das Schieberegler-Symbol für
  die Projekteinstellungen (Einstellungen, Info und Verlauf), auf **Exportieren**
  (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) zum Rendern oder auf das Menüsymbol für die
  Anwendungs-**Einstellungen** (<kbd>Ctrl+,</kbd> / <kbd>⌘,</kbd>) und
  **Tastenkürzel** (<kbd>Ctrl+?</kbd> / <kbd>⌘?</kbd>).

## Inspektor, Medienablage und Quelle

Der linke Bereich passt seine Tabs an deine aktuelle Auswahl an:

| Auswahl | Angezeigte Tabs | Zweck |
| --- | --- | --- |
| Nichts ausgewählt | Medienablage | Projektdateien durchsuchen, auf **+** klicken (Datei importieren… oder Neue Ebi-Datei), Assets auf Spuren ziehen und die [Projektserver](../servers/project-server.md)-Synchronisierung verwalten. |
| Video- oder Audioclip | Effekt, Quelle | Wiedergabe, Transformationen und [Modifikatoren](effects.md) unter „Effekt“ anpassen oder das ungetrimmte Quellmedium unter „Quelle“ auf einer eigenen Zeitachse durchsuchen, ohne den Abspielkopf der Zeitleiste zu bewegen. Klicke auf Info (ⓘ) für Stream-Details. |
| [Ebi-Clip](media.md#ebi-clips) | Effekt, Quelle (Quelle / Vorschau) | „Effekt“ zeigt [`reflect(...)`](../ebi/variables.md#reflected-inputs)-Eingaben und Signals-Verbindungen; „Quelle“ wechselt zwischen dem integrierten Ebi-Code-Editor und einer isolierten Szenenvorschau. |
| [Untertitel-Clip](media.md#captions) | Text, Effekt, Quelle | Text und Schreibrichtung unter „Text“ bearbeiten oder Layout- und Darstellungsüberschreibungen unter „Effekt“ aktivieren. |
| [Übergang](transitions.md) | Effekt, Quelle | Übergangsart und Kurve unter „Effekt“ wählen oder eine A/B-Demonstration unter „Quelle“ abspielen. |
| Spur oder Kommentar | Spur / Inspizieren oder Kommentar | Spuren ein- oder ausschalten, Sprache der Untertitelspur festlegen oder Zeitleistennotizen bearbeiten. |

## Vorschau-Werkzeugleiste

Am linken Rand der Vorschau-Leinwand:

- Klicke auf die Live-FPS-Zahl, um den Leistungsinspektor zu öffnen
  (Frame-Zeiten, Leeren und JSON kopieren).
- Schalte Sicherheitsbereichs- und Ausrichtungshilfslinien um (Scrollen zum
  Zoomen der Leinwand, Ziehen mit der mittleren Maustaste zum Verschieben,
  Mittelklick zum Einpassen).
- Wenn ein [Inferenzserver](../servers/compute-server.md) OCR bereitstellt,
  pausiere die Wiedergabe und klicke auf Textauswahl, um Text direkt aus dem
  gerenderten Videoframe zu markieren und zu kopieren.
- Beim Auswählen eines [Zeichenclips](effects.md#paint-clips-and-tools) werden
  die Vektorzeichen- und Zwiebelschalen-Werkzeuge an derselben Leiste angefügt.

## Scopes und Audiomonitor

Scopes ist der rechte Analysebereich, getrennt vom Inspektor. Das Fokussieren
eines Clips schaltet Scopes automatisch auf die Standardansicht für diesen
Cliptyp um, und über das obere Menü kannst du jederzeit einen anderen Modus
wählen:

| Fokussierter Clip | Standardmodus | Verfügbare Modi im Dropdown |
| --- | --- | --- |
| Videoclip oder keine Auswahl | Wellenform | Wellenform und RGB-Parade (Live-GPU-Farbscopes des zusammengesetzten Frames). |
| Audioclip | Spektrogramm | Spektrogramm, Frequenzspektrum, Stereo-Wellenform (Links und Rechts), Wellenform und RGB-Parade. |
| Ebi-Clip | Ebi-Elementbaum | Live-Elementbaum oben und berechnete Stil-/Layout-Eigenschaften unten, mit einer Schaltfläche zum Auswählen von Elementen auf der Leinwand (plus Wellenform und RGB-Parade). |

### Live-Audiopegelanzeige

Klicke mit der rechten Maustaste auf die Kopfzeile links vom Zeitlineal, um das
Zeitleisten-Menü zu öffnen. Aktiviere **Audiomonitor anzeigen**, um die
Stereo-Spitzenpegel in dB am rechten Rand der Zeitleiste zu sehen.
