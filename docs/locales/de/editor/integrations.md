# Integrationen

Shrimply lässt sich mit externen Anwendungen, Codecs und Entwicklertools integrieren, die unter **Einstellungen → Integrationen** konfiguriert werden:

- **[Blender](integrations/blender.md)** – `.blend`-Szenen direkt auf der Zeitleiste rendern.
- **[Manim](integrations/manim.md)** – ManimGL-Python-Szenen ausführen und Parameter im Inspektor bereitstellen.
- **[Unfreie Codecs](integrations/nonfree-codecs.md)** – Blackmagic RAW (`.braw`) und RED (`.r3d`) Clips decodieren.
- **[GitHub Copilot](integrations/copilot.md)** – Inline-Vorschläge für Eigenschaftsausdrücke und eigenständige Ebi-Dateien im Code-Tab.
- **[CLI](cli.md)** – Die Befehle `shrimply` und `ebi` in deinem `PATH` installieren.

## Vertrauenswürdige Quellen

Blender- und Manim-Dateien können beliebigen Code unter deinem Benutzerkonto ausführen. Shrimply fragt vor dem Untersuchen oder Rendern einer Datei nach, die du noch nicht freigegeben hast. Zur Auswahl stehen **Abbrechen**, **N Dateien vertrauen** und **N Ordnern vertrauen**.

- **N Dateien vertrauen** gilt auch für spätere Änderungen unter genau diesen Pfaden.
- **N Ordnern vertrauen** gilt für alles in diesen Ordnern, einschließlich neuer Dateien.

Freigaben werden unter **Einstellungen → Vertrauenswürdige Quellen** gespeichert, nicht in der Projektdatei. Das Verschieben einer Datei aus einem vertrauenswürdigen Pfad heraus löst die Abfrage erneut aus.

Das Vertrauen erstreckt sich auf alles, was diese Datei importiert oder ausführt – dies ist keine Sandbox. Gib nur Dateien frei, die du kontrollierst oder deren Autoren du vertraust.

[Ebi](../ebi/quickstart.md)-Szenen (`.ebi`) laufen innerhalb des eingeschränkten Compilers von Ebi und führen keine beliebigen externen Programme aus.
