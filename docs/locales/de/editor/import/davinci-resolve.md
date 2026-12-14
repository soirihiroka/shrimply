# DaVinci Resolve

Öffne ein DaVinci-Resolve-Projekt (`.drp`, exportiert aus dem Projektmanager) oder
eine Zeitleiste (`.drt`, exportiert aus der ausgewählten Zeitleiste). Für
alternative Zeitleisten-Exporte aus Resolve akzeptiert Shrimply auch
[OpenTimelineIO](otio.md) (`.otio`),
[Final Cut Pro XML](final-cut-pro.md) (`.fcpxml`) und
[älteres Final Cut Pro 7 XML](premiere.md) (`.xml`). Siehe
[Importieren](../import.md#media-handling-on-import) für die Handhabung von MKV
und WebM.

Nur die unten mit **Unterstützt** und **Angenähert** markierten Zeilen werden
konvertiert; alles andere wird ausgelassen.

| DaVinci-Resolve-Funktion | Status | Was du erhältst |
| --- | --- | --- |
| Zeitleistenauswahl | Angenähert | Verwendet die aktive Zeitleiste, sofern erkannt, andernfalls die erste Zeitleiste. Exportiere einzelne `.drt`-Dateien, um weitere Zeitleisten zu importieren. |
| Projektname, Bildrate und Leinwandgröße | Unterstützt | Werden aus der Zeitleiste übernommen (der Projektname fällt auf den Resolve-Projektnamen zurück). |
| Video- und Audiospuren | Unterstützt | Werden in der Reihenfolge importiert. |
| Spur-Flags (Sichtbarkeit, Stummschaltung, Sperre, Routing) | Nicht importiert | Ausgelassen. |
| Clips, Schnittpositionen, Lücken und Quell-Trimmungen | Unterstützt | Positionen relativ zum Zeitleistenanfang, Quell-Trimmungen, Stream-Index und Medien-Bildrate bleiben erhalten. |
| Überlappende Clips | Angenähert | Werden auf benachbarte Spuren verschoben. |
| Dateibasierte Medienreferenzen | Unterstützt | Lokale Pfade werden aufgelöst und Offline-Dateien behalten ihre Pfade zum erneuten Verknüpfen. Clips ohne dateibasierte Quelle werden übersprungen. |
| Compound-Clips und verschachtelte Zeitleisten | Angenähert | Werden zu gefalteten Sequenzen. Verschachtelte Zeitleisten mit einer anderen Bildrate oder Leinwandgröße werden an das umschließende Projekt angepasst; Clips, die nach der Anpassung kürzer als ein Ausgabe-Frame sind, werden übersprungen. |
| Retiming und Geschwindigkeitsänderungen | Nicht importiert | Ausgelassen; Clips werden mit normaler Geschwindigkeit abgespielt. |
| Übergänge und Nicht-Clip-Elemente der Zeitleiste | Nicht importiert | Ausgelassen. |
| Effekte, Fusion-Titel und -Kompositionen sowie Color-Gradings | Nicht importiert | Ausgelassen. |
| Untertitel | Nicht importiert | Ausgelassen. |
| Clip-Marker | Nicht importiert | Ausgelassen. |
| Fairlight-Audioeffekte und -Routing | Nicht importiert | Ausgelassen. |
