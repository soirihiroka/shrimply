# Web (Experimentell)

Der Web-Editor ist experimentell und wird nicht für produktive Arbeit empfohlen. Verwende für echte Projekte eine native Version.

## Voraussetzungen

- Ein Desktop-Browser mit aktiviertem WebGPU, WebCodecs und Hardwarebeschleunigung (wie Chrome oder Edge).

## Im Browser öffnen

Öffne [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) (Tumbleweed) oder [dev.shrimply.pages.dev/editor](https://dev.shrimply.pages.dev/editor/) (Dev), um Shrimply ohne Installation direkt im Browser auszuprobieren.

Um auf einem Multi-GPU-System eine dedizierte oder integrierte GPU zu bevorzugen, öffne **Einstellungen → Leistung**, ändere die WebGPU-Energiepräferenz (Hohe Leistung, Browser-Standard oder Niedriger Energieverbrauch) und lade den Tab neu.

## Projekte speichern

- **Dieser Browser** (Standard) speichert Projekte in deinem aktuellen Browserprofil, sodass du sie bei späteren Besuchen wieder öffnen kannst. Das Löschen von Websitedaten entfernt im Browser gespeicherte Projekte.
- **Lokale Datei** liest und schreibt eine `.shrimp`-Datei auf der Festplatte in Browsern mit nativem Dateizugriff.
- **Projektserver** öffnet gemeinsame Projekte, wenn eine Verbindung zu einem [Projektserver](../servers/project-server.md) unter **Einstellungen → Server → Projektserver** besteht.

Wähle **Speichern unter**, um eine `.shrimp`-Sicherungskopie auf die Festplatte herunterzuladen, und bewahre deine Quellmediendateien auf, damit du sie beim Browser- oder Gerätewechsel neu verknüpfen kannst.

## Nur auf dem Desktop verfügbare Funktionen

- Externe Prozesstools ([Blender](integrations/blender.md), [Manim](integrations/manim.md), [Unfreie Codecs](integrations/nonfree-codecs.md), [GitHub Copilot](integrations/copilot.md), [CLI](cli.md) und **Pausen entfernen**) erfordern eine Desktop-Installation.
- Die WebCodecs-Video-Encoder im Browser exportieren keine transparenten Videospuren (verwende GIF oder APNG für Transparenz oder exportiere auf dem Desktop).
