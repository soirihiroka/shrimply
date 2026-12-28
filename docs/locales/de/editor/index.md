# Arbeitsbereich

Erstelle ein Projekt, lege Leinwandabmessungen und Bildrate fest und arbeite in
vier Bereichen: dem Inspektor links, der Vorschau in der Mitte, den Scopes
rechts und der Zeitleiste unten.

![Shrimply-Arbeitsbereich mit dem Zeitleisten-Menü links vom Zeitlineal und dem Audiomonitor rechts](../img/editor-workspace-scopes.svg)

Wähle auf dem Desktop für jedes Projekt eine neue `.shrimplydb`-Datei. Diese Datenbank speichert Zeitleiste, Projektdateien, Medienreferenzen, Bearbeitungen, Branches und Checkpoints. Bewahre die Originalmedien auf. Schließe alle Sitzungen, bevor du die Datenbank kopierst, damit ausstehende Schreibvorgänge aus dem Journal in die Projektdatei übernommen wurden.

Öffne **Projekteinstellungen → Verlauf**, um den [Branch-Graphen](../servers/project-server.md#shared-projects-and-version-history) anzuzeigen. **Zu dieser Version wechseln** startet bei einer beliebigen Revision. Die erste Bearbeitung erstellt einen Branch. **Als Standard festlegen** ändert, welcher Branch beim nächsten Mal geöffnet wird. Wähle bei einer beliebigen Revision **Checkpoint erstellen…**, um die Bearbeitungen seit dem vorherigen Checkpoint zu gruppieren. Das Hinzufügen eines früheren Checkpoints teilt die Gruppe automatisch. Projekt-**Tags** organisieren Projekte im Launcher.

Verwende **Speichern unter…**, um ein Format zu wählen. Eine neue `.shrimplydb` öffnet eine Kopie mit allen lokalen Branches, Revisionen und Checkpoints. Wähle einen neuen Dateinamen und halte die Originalmedien verfügbar. Eine `.shrimp`-Momentaufnahme enthält nur die aktuelle Revision und belässt dich im geöffneten Branch. Das Öffnen einer Momentaufnahme importiert eine neue Datenbank und lässt die Originaldatei unverändert.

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

Der Bereich **Scopes** befindet sich rechts neben dem Player. Wähle oben einen Tab oder öffne **…**, um Tabs anzuzeigen, die nicht mehr passen. Ziehe die Trennlinie, um Platz für weitere Tabs zu schaffen. Durch Auswählen eines Clips öffnet sich dessen Standardansicht, sofern die Konsole nicht aktiv ist.

| Fokussierter Clip | Standard-Tab | Weitere Analyse-Tabs |
| --- | --- | --- |
| Videoclip oder keine Auswahl | Waveform | RGB-Parade |
| Audioclip | Spektrogramm | Frequenzspektrum, Stereo-Waveform, Waveform, RGB-Parade |
| Ebi-Clip | Elemente | Waveform, RGB-Parade |

Wähle bei Ebi-Clips ein Element im Baum aus oder nutze die Zeiger-Schaltfläche, um es in der Vorschau auszuwählen. Der untere Bereich zeigt die Eigenschaften des ausgewählten Elements an.

**Konsole** zeigt aktuelle Protokollmeldungen des laufenden Editors an. Scrolle nach oben, um das automatische Scrollen zu pausieren, und kehre nach unten zurück, um neuen Meldungen zu folgen. **Kopieren** kopiert den angezeigten Verlauf. **Leeren** löscht diesen Verlauf.

### Live-Audiopegelanzeige

Klicke mit der rechten Maustaste auf die Kopfzeile links vom Zeitlineal, um das
Zeitleisten-Menü zu öffnen. Aktiviere **Audiomonitor anzeigen**, um die
Stereo-Spitzenpegel in dB am rechten Rand der Zeitleiste zu sehen.
