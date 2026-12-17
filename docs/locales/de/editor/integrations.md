# Integrationen

Konfiguriere externe Anwendungen, KI-Backends, Kamera-RAW-Decoder und
Code-Vervollständigungen unter **Einstellungen → Integrationen** (wie du
`shrimply` und `ebi` in deinem `PATH` installierst, erfährst du unter
[CLI](cli.md)):

- [Blender](integrations/blender.md): `.blend`-Szenen direkt auf Videospuren rendern sowie Szenen, Ansichtsebenen und Kameras im Inspektor auswählen.
- [Manim](integrations/manim.md): ManimGL-Python-Szenen auf der Zeitleiste ausführen und Parameter als Inspektor-Steuerelemente bereitstellen.
- [Unfreie Codecs](integrations/nonfree-codecs.md): RED-R3D- (`.r3d`) und Blackmagic-RAW-Clips (`.braw`) auf dem Desktop dekodieren.
- [Lokale KI](integrations/local-ai.md): Sprachtranskription und -synthese, Stimmumwandlung, Video- und Audiogenerierung, SAM-2-Segmentierung, 3D-Kameratracking sowie Vorschau-OCR über einen selbst gehosteten [Inferenzserver](../servers/compute-server.md).
- [Google AI](integrations/google-ai.md): Cloud-basierte Video- und Audiogenerierung mit einem Google AI-API-Schlüssel.
- [GitHub Copilot](integrations/copilot.md): Inline-Vervollständigungen für [Eigenschaftsausdrücke](../ebi/expressions.md) und `.ebi`-Dateien im Quell-Editor.

## Vertrauenswürdige Quellen

Blender- und Manim-Dateien führen Code unter deinem Benutzerkonto aus, daher
fragt Shrimply vor dem Untersuchen oder Rendern eines nicht vertrauenswürdigen
Pfads nach deiner Freigabe:

- **N Dateien vertrauen** gibt genau diese Dateipfade für zukünftige Bearbeitungen frei.
- **N Ordnern vertrauen** gibt alles in diesen Ordnern frei, einschließlich neu erstellter Dateien.

Freigaben werden unter **Einstellungen → Vertrauen** (Vertrauenswürdige Quellen)
gespeichert, nicht in `.shrimp`-Projektdateien; das Verschieben einer Datei aus
einem vertrauenswürdigen Pfad heraus löst die Abfrage erneut aus. Das Vertrauen
gilt für alles, was diese Datei importiert oder ausführt. Es handelt sich nicht
um eine Sandbox – gib daher nur Dateien frei, die du kontrollierst oder denen du
vertraust.

[Ebi](../ebi/quickstart.md)-Szenen (`.ebi`) laufen innerhalb des eingeschränkten
Interpreters von Ebi, ohne externe Programme auszuführen.
