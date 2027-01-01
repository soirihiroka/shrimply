# Zeitleiste

## Spuren

| Spur | Inhalt |
| --- | --- |
| Video | Videomaterial, Bilder, Text, Formen, Paint-Zeichnungen, 3D-Szenen und prozedurale Clips. Obere Spuren überlagern untere Spuren. |
| Audio | Musik, Dialoge, Aufnahmen und generierte Sprache. |
| Untertitel | Zeitgesteuerte Untertitel, die du im Video rendern oder [separat exportieren](export.md#captions-and-plain-text) kannst. |
| Kommentare | Farbcodierte Zeitleistennotizen, die von Vorschau und Export ausgeschlossen sind. |

Klicke auf <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="Hinzufügen"> **Hinzufügen**
in einem Spurkopf (oder ziehe Dateien aus dem Dateimanager oder der Medienablage), um
Medien am Abspielkopf zu platzieren. Wenn mehrere Spuren desselben Typs ausgewählt sind, wird die
Datei jeder davon hinzugefügt. Neu erstellte Elemente enden vor dem nächsten Clip auf
derselben Spur.

Um Untertitel in bearbeitbaren Text umzuwandeln, wähle einen oder mehrere Untertitel aus, klicke mit der rechten Maustaste auf einen davon und wähle **In Textclips umwandeln**. Jeder ausgewählte Untertitel wandert auf eine neue Videospur für seine Quellspur und behält seine Start- und Endzeiten. Nicht ausgewählte Untertitel bleiben an ihrem Platz.

Um eine gesamte Untertitelspur zu ersetzen, klicke mit der rechten Maustaste auf deren Spurkopf und wähle **In Videospur umwandeln**. Umgewandelter Text erscheint im Video und ist nicht mehr in Untertitel-Exporten enthalten. Rückgängig stellt die ursprünglichen Untertitel wieder her.

## Werkzeugleiste und Kollisionsmodi beim Ziehen

Die vertikale Leiste am linken Rand der Zeitleiste steuert das Einrasten,
die Zeigerwerkzeuge und was passiert, wenn ein gezogener Clip vorhandene Clips überlappt:

| Gruppe | Werkzeug | Tastenkürzel | Verhalten |
| --- | --- | --- | --- |
| Einrasten | Magnet | <kbd>N</kbd> | Rastet Verschiebungen, Trimms und Schnitte am Abspielkopf, an Clip-Kanten, an Wiederholungszyklen und an [erkannten Beats](#beat-detection) ein. |
| Cursor | Zeiger | <kbd>V</kbd> | Clips auswählen, ziehen und trimmen (<kbd>Alt+X</kbd> wechselt zwischen Zeiger und Schneiden). |
| Cursor | Schneiden | <kbd>C</kbd> | Klicke auf einen Clip, um ihn an diesem Frame zu teilen. |
| Ziehmodus | Überschreiben / Einfügen | <kbd>Alt+O</kbd> | Trimmt oder teilt darunterliegende Clips dort, wo du einen Clip ablegst. |
| Ziehmodus | Blockieren | <kbd>Alt+B</kbd> | Stoppt gezogene Clips an benachbarten Clips auf derselben Spur. |
| Ziehmodus | Neue Spur | <kbd>Alt+N</kbd> | Legt kollidierende Clips auf einer neuen Spur ab, statt sie zu überschreiben. |

## Bearbeiten, Gruppen und gefaltete Sequenzen

- Ziehe die linke oder rechte Kante eines Clips zum Trimmen, drücke <kbd>S</kbd>, um alle
  Spuren am Abspielkopf zu teilen (<kbd>Ctrl+K</kbd> / <kbd>⌘K</kbd> teilt nur ausgewählte
  Clips), oder drücke <kbd>Q</kbd> und <kbd>W</kbd>, um Clip-Anfang oder -Ende per Ripple-Trim
  an den Abspielkopf anzupassen.
- Wähle Clips aus (oder klicke auf eine leere Lücke auf einer Spur) und drücke <kbd>D</kbd> oder
  <kbd>Delete</kbd> zum Löschen; verwende <kbd>Shift+D</kbd> oder <kbd>Shift+Delete</kbd>
  für Ripple-Löschen, um die Lücke zu schließen. Auf dem Desktop kannst du per Rechtsklick auf einen Audioclip
  **Pausen entfernen** wählen, um stille Abschnitte automatisch herauszuschneiden.
- Drücke <kbd>Ctrl+G</kbd> / <kbd>⌘G</kbd>, um Clips zu gruppieren, sodass sie gemeinsam verschoben werden
  (<kbd>Ctrl+Shift+G</kbd> / <kbd>⌘⇧G</kbd> hebt die Gruppierung auf).
- Klicke mit der rechten Maustaste auf ausgewählte Clips und wähle **Sequenz einklappen**, um sie direkt auf
  der Zeitleiste zu verschachteln. In einer aufgeklappten gefalteten Sequenz kannst du per Rechtsklick oben
  oder unten Spuren hinzufügen, Clips wieder herausbewegen oder **Ordnerverknüpfung lösen** wählen, um
  eine unabhängige Kopie zu lösen.

## Beat-Erkennung

Shrimply kann Rhythmus- und Musikclips analysieren, um Takt- und Beat-Linien über
die Zeitleiste zu zeichnen und taktsynchrones Schneiden zu ermöglichen.

![Beat-Erkennungsraster mit durchgezogenen grünen Taktlinien samt Punkten bei jedem vierten Beat und gestrichelten grünen Beat-Linien](../img/editor-beat-grid.svg)


### Beat-Einrasten aktivieren

Das Einrasten auf Beats kombiniert die clipweise Analyse mit dem Zeitleisten-Einrasten:

1. Wähle einen dateibasierten Audioclip aus und aktiviere **Beat-Erkennung** im
   Tab „Effekt“ des Inspektors (oder klicke mit der rechten Maustaste auf den Audioclip in der Zeitleiste und
   wähle **Beaterkennung aktivieren**).
2. Aktiviere den Magneten (<kbd>N</kbd>) in der Werkzeugleiste.
3. Klicke mit der rechten Maustaste auf den Kopf links neben dem Zeitlineal, um das Zeitleisten-Menü
   zu öffnen. Prüfe, ob **Beats anzeigen** aktiv ist (Standard).

### Beat-Markierungen lesen und entfernen

- Jeder 4. Beat (ein Takt) zeichnet eine durchgezogene grüne Linie über die Spuren mit einem grünen
  Punkt auf dem Audioclip; Zwischenbeats zeichnen gestrichelte grüne Linien. Beim Herauszoomen
  werden zuerst die Beat-Linien und bei sehr weitem Zoom auch die Taktlinien ausgeblendet.
- Markierungen folgen automatisch der [Wiedergabegeschwindigkeit](effects.md#built-in-clip-cards) des Clips
  (einschließlich Rückwärtswiedergabe) und dem Wiederholungsmodus und rasten auf dem Projekt-Frame-Raster
  ein.
- Clips ohne gleichmäßigen Puls melden *Kein zuverlässiger Beat erkannt*. Beat-Markierungen
  sind automatisch und lassen sich nicht manuell verschieben; deaktiviere **Beat-Erkennung** am
  Clip, um sie zu entfernen.

## Aufnahme und Live-Erfassung

- Bewege den Abspielkopf zur Startzeit und klicke auf das Aufnehmen-Symbol im Spurkopf einer Video- oder Audiospur. Die Wiedergabe läuft während der Aufnahme weiter und stoppt automatisch vor dem nächsten Clip auf dieser Spur.
- Klicke mit der rechten Maustaste auf das Aufnehmen-Symbol einer Spur, um zwischen Mikrofoneingängen, **Bildschirmaufnahme** (Desktop) oder Kameraeingängen (Web) zu wählen.
- Wähle **Hinzufügen → Clip hinzufügen… → Live-Video** oder **Live-Mikrofon**, um einen wiederverwendbaren Aufnahmeslot auf der Zeitleiste zu platzieren und die Aufnahme über den Inspektor zu steuern.
- Wähle unter Android einen **Live-Video**-Clip aus und wähle unter **Live-Eingang** eine Kamera. Tippe auf **Kamera aktivieren** für ein lokales Projekt oder **Kamera mit Projekt teilen** für ein geteiltes Projekt. Erlaube den Kamerazugriff und tippe auf **Clip aufnehmen**. Die Aufnahme erfolgt nur mit Video. Beim Verlassen des Editors wird die Kamera gestoppt.

## Tastenkürzel und Vorlagen

Drücke <kbd>Ctrl+?</kbd> / <kbd>⌘?</kbd> (oder wähle **Tastenkürzel** im
Projektmenü), um Belegungen in allen neun Bereichen zu durchsuchen und anzupassen oder
`shrimply-shortcuts.toml`-Dateien zu importieren und zu exportieren. Die Vorlagenauswahl umfasst
Shrimply (Standard), Premiere Pro, DaVinci Resolve, Final Cut Pro, Kdenlive,
VEGAS Pro, CapCut, Windows und Bog.

| Standard-Tastenkürzel | Aktion |
| --- | --- |
| <kbd>Space</kbd>, <kbd>K</kbd>, <kbd>L</kbd> | Wiedergabe/Pause, Pause und Vorwärtswiedergabe (<kbd>L</kbd> erneut drücken zum Beschleunigen) |
| <kbd>Left</kbd> / <kbd>Right</kbd> (<kbd>Shift</kbd> für ±5) | 1 Frame (oder 5 Frames) vor- bzw. zurückspringen |
| <kbd>Up</kbd> / <kbd>Down</kbd> | Zum vorherigen oder nächsten Schnittpunkt springen |
| <kbd>S</kbd> / <kbd>Ctrl+K</kbd> (<kbd>⌘K</kbd>) | Alle Spuren teilen / ausgewählte Clips am Abspielkopf teilen |
| <kbd>Q</kbd> / <kbd>W</kbd> | Clip-Anfang oder -Ende per Ripple-Trim bis zum Abspielkopf kürzen |
| <kbd>D</kbd> / <kbd>Shift+D</kbd> | Auswahl oder Lücke löschen / Auswahl per Ripple-Löschen entfernen |
| <kbd>Ctrl+D</kbd> (<kbd>⌘D</kbd>) / <kbd>Ctrl+R</kbd> (<kbd>⌘R</kbd>) | Auswahl duplizieren / Clip-Geschwindigkeit ändern |
| <kbd>Ctrl+Shift+V</kbd> (<kbd>⌘⇧V</kbd>) | Eigenschaften auf ausgewählten Clips ersetzen |
| <kbd>Z</kbd> / <kbd>F11</kbd> (<kbd>⌘⌃F</kbd>) | Zeitleisten-Zoom / Vollbildvorschau umschalten |
