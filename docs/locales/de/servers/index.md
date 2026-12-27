# Server

Shrimply bearbeitet und exportiert lokal ohne Server. Zwei optionale,
selbst gehostete Server – beide unter **Einstellungen → Server** konfiguriert –
ergänzen gemeinsames Bearbeiten und Remote-GPU-Inferenz.

| Server | Einstellungsbereich | Zweck | Standardport | Anmeldung |
| --- | --- | --- | --- | --- |
| [Projektserver](project-server.md) | Projektserver | Geteilte Projekte, Revisionsverlauf, synchronisierte Medien und Live-Aufnahme-Relay | `27486` | Benutzername und Passwort |
| [Rechenserver](compute-server.md) | Inferenzserver | Sprache-zu-Text, Text-zu-Sprache, Stimmkonvertierung, Vorschau-OCR, SAM-2-Segmentierung, 3D-Kameratracking und Videogenerierung | `27487` | Keine (vertrauenswürdiges Netzwerk oder Proxy) |

## Welcher Server ausgeführt werden sollte

- Für die lokale Einzelbearbeitung wird keiner der beiden Server benötigt.
- Starten Sie einen [Projektserver](project-server.md), um gemeinsam an
  geteilten Timelines zu arbeiten, Medien zwischen Geräten zu synchronisieren
  oder Projektrevisionen über die [CLI](../editor/cli.md) zu verwalten.
- Starten Sie einen [Rechenserver](compute-server.md) auf einem
  x86-64-Linux-System (mit NVIDIA-GPU für CUDA-Modelle oder nur mit CPU für
  unterstützte Modelle) und fügen Sie ihn unter
  **Einstellungen → Server → Inferenzserver** hinzu. Für Cloud-Video- und
  Audiogenerierung ohne eigenen Server verwenden Sie einen
  [Google AI API-Schlüssel](../editor/integrations/google-ai.md).

Um einen der beiden Server aus dem Quellcode zu bauen oder auszuführen, siehe
[Server-Entwicklung](development.md).
