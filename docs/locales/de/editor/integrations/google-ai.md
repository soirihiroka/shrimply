# Google AI

Verbinde einen Google AI-API-Schlüssel, um Cloud-Clips für Videogenerierung und
Audiogenerierung auszuführen, ohne einen lokalen
[Rechenserver](../../servers/compute-server.md) zu hosten. Für selbst gehostete
Sprachwerkzeuge, Segmentierung, 3D-Kameratracking, OCR und lokale Generierung
siehe [Lokale KI](local-ai.md).

## Einen API-Schlüssel konfigurieren

Öffne **Einstellungen → Integrationen → Google AI** und füge einen Google
AI-API-Schlüssel ein, oder setze die Umgebungsvariable `GEMINI_API_KEY`, bevor
du Shrimply startest. Sobald ein Schlüssel konfiguriert ist, fragt Shrimply
verfügbare Google AI-Modelle für Video- und Audiogenerierung automatisch ab.

## Video- und Audiogenerierung

Wähle auf einer Video- oder Audiospur **Hinzufügen → Clip hinzufügen… →
Videogenerierung** oder **Audiogenerierung**. Wähle im Tab „Effekt“ des
Inspektors ein Google AI-Modell, gib deinen Prompt und eventuelle
Referenz-Medienclips ein und klicke auf **Generieren** (**Neu generieren**
ersetzt den erzeugten Clip).
