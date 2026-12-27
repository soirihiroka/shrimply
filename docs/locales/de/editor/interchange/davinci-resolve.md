# DaVinci Resolve

Shrimply importiert native DaVinci-Resolve-Projekte (`.drp`, exportiert aus dem
Projektmanager) und Zeitleisten (`.drt`, exportiert aus der ausgewählten
Zeitleiste). Für eine umfassendere Unterstützung von Effekten, Markern und
Geschwindigkeiten – oder um Bearbeitungen wieder zurück an DaVinci Resolve zu
exportieren – verwende [OpenTimelineIO](otio.md) (`.otio`),
[Final Cut Pro XML](final-cut-pro.md) (`.fcpxml`),
[Final Cut Pro 7 XML](premiere.md) (`.xml`) oder
[CMX 3600 EDL](edl.md) (`.edl`). Siehe
[Zeitleisten-Austausch](../interchange.md#media-handling) für Medienpfade und
die Handhabung von MKV/WebM.

## Import (`.drp` / `.drt`)

Nur die unten mit **Unterstützt** und **Angenähert** markierten Zeilen werden
konvertiert; alles andere wird ausgelassen.

| DaVinci-Resolve-Funktion | Status | Was du erhältst |
| --- | --- | --- |
| Zeitleistenauswahl | Angenähert | Verwendet die aktive Zeitleiste, sofern erkannt, andernfalls die erste Zeitleiste. Exportiere einzelne `.drt`-Dateien, um weitere Zeitleisten zu importieren. |
| Projektname, Bildrate und Leinwandgröße | Unterstützt | Werden aus der Zeitleiste übernommen (der Projektname fällt auf den Resolve-Projektnamen zurück). |
| Video- und Audiospuren | Unterstützt | Werden in der Reihenfolge importiert. |
| Spur-Flags (Sichtbarkeit, Stummschaltung, Sperre, Routing) | Nicht importiert | Ausgelassen. |
| Clips, Schnittpositionen, Lücken, Quell-Trimmungen und Clip-Aktivierung | Unterstützt | Positionen relativ zum Zeitleistenanfang, Quell-Trimmungen, Stream-Index, Medien-Bildrate und Aktivierungsstatus des Clips bleiben erhalten. |
| Überlappende Clips | Angenähert | Werden auf benachbarte Spuren verschoben. |
| Dateibasierte Medienreferenzen | Unterstützt | Lokale Pfade werden aufgelöst und Offline-Dateien behalten ihre Pfade zum erneuten Verknüpfen. Clips ohne dateibasierte Quelle werden übersprungen. |
| Compound-Clips und verschachtelte Zeitleisten | Angenähert | Werden zu gefalteten Sequenzen. Verschachtelte Zeitleisten mit einer anderen Bildrate oder Leinwandgröße werden an das umschließende Projekt angepasst; Clips, die nach der Anpassung kürzer als ein Ausgabe-Frame sind, werden übersprungen. |
| Übergänge (`Sm2TiTransition`) | Angenähert | Video- und Audio-Übergänge zwischen angrenzenden Clips werden zu passenden Shrimply-Schnittübergängen; Übergänge an den Rändern werden zu Ein- oder Ausblendungen. |
| Untertitel (`SubtitleTrackVec`) | Angenähert | Reintext-Untertitelelemente werden als Shrimply-Untertitel mit Standardstil importiert; unlesbare Untertitelelemente werden übersprungen. |
| Retiming und Geschwindigkeitsänderungen | Nicht importiert | Ausgelassen; Clips werden mit normaler Geschwindigkeit abgespielt. Exportiere `.otio` oder `.fcpxml` aus Resolve, um Geschwindigkeitsänderungen zu übertragen. |
| Effekte, Fusion-Titel und -Kompositionen sowie Color-Gradings | Nicht importiert | Ausgelassen. |
| Clip-Marker | Nicht importiert | Ausgelassen. Exportiere `.otio`, `.fcpxml` oder `.xml` aus Resolve, um Marker zu übertragen. |
| Fairlight-Audioeffekte und -Routing | Nicht importiert | Ausgelassen. |

## Export nach DaVinci Resolve

Shrimply schreibt keine nativen `.drp`- oder `.drt`-Datenbanken. Um eine
Shrimply-Zeitleiste an DaVinci Resolve zu senden, exportiere eines der von
Resolve unterstützten Austauschformate unter **Exportieren → Dateityp**:

- **[Final Cut Pro XML](final-cut-pro.md)** (`.fcpxml`) — Beste Gesamttreue für
  Keyframes, Transformation, Zuschneiden, Mischmodi, Retiming, Titel,
  Untertitel und gängige Effekte.
- **[Final Cut Pro 7 XML](premiere.md)** (`.xml`) — Gute Alternative für
  ganzzahlige oder NTSC-Zeitleisten mit verknüpften A/V-Gruppen und Keyframes.
- **[OpenTimelineIO](otio.md)** (`.otio`) — Saubere Schnittstruktur,
  eingeklappte Sequenzen, konstante Geschwindigkeit und Marker.
- **[CMX 3600 EDL](edl.md)** (`.edl`) — Einspurige Schnitte, Überblendungen
  und Marker für klassische Conform-Workflows.
