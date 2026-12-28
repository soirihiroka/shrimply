# Integrationen

Konfiguriere externe Anwendungen, KI-Backends, Kamera-RAW-Decoder und Code-Vervollständigungen unter **Einstellungen → Integrationen** (wie du `shrimply` und `ebi` in deinem `PATH` installierst, erfährst du unter [CLI](cli.md)):

- Mit [Medienlinks einfügen](media.md#pasting-media-links) kannst du über yt-dlp von YouTube und X importieren oder einen direkten Pixabay-Dateilink importieren.
- [Blender](integrations/blender.md): Rendere `.blend`-Szenen direkt auf Videospuren und wähle Szenen, View Layers und Kameras im Inspektor aus (nur lokale Desktop-Projekte; nicht kompatibel mit [Project Server](../servers/project-server.md)).
- [Manim](integrations/manim.md): Führe ManimGL-Python-Szenen auf der Zeitleiste aus und stelle Parameter als Inspektor-Steuerelemente bereit (nur lokale Desktop-Projekte; nicht kompatibel mit [Project Server](../servers/project-server.md)).
- [Unfreie Codecs](integrations/nonfree-codecs.md): Dekodiere RED R3D- (`.r3d`) und Blackmagic RAW-Clips (`.braw`) auf dem Desktop.
- [Lokale KI](integrations/local-ai.md): Sprachtranskription und -synthese, Stimmenkonvertierung, Video- und Audiogenerierung, SAM-2-Segmentierung, 3D-Kameratracking und Vorschau-OCR über einen selbst gehosteten [Inferenzserver](../servers/compute-server.md).
- [Google AI](integrations/google-ai.md): Cloud-Video- und Audiogenerierung mit einem Google-AI-API-Schlüssel.
- [GitHub Copilot](integrations/copilot.md): Inline-Vervollständigungen für [Eigenschaftsausdrücke](../ebi/expressions.md) und `.ebi`-Dateien im Quelltext-Editor.

## Vertrauenswürdige Quellen

Blender- und Manim-Dateien führen Code unter deinem Benutzerkonto aus, daher
fragt Shrimply vor dem Untersuchen oder Rendern eines nicht vertrauenswürdigen
Pfads nach deiner Freigabe:

- **N Dateien vertrauen** gibt genau diese Dateipfade für zukünftige Bearbeitungen frei.
- **N Ordnern vertrauen** gibt alles in diesen Ordnern frei, einschließlich neu erstellter Dateien.

Freigaben werden unter **Einstellungen → Vertrauen** (Vertrauenswürdige Quellen)
gespeichert, nicht in `.shrimplydb`-Projektdateien; das Verschieben einer Datei aus
einem vertrauenswürdigen Pfad heraus löst die Abfrage erneut aus. Das Vertrauen
gilt für alles, was diese Datei importiert oder ausführt. Es handelt sich nicht
um eine Sandbox – gib daher nur Dateien frei, die du kontrollierst oder denen du
vertraust.

[Ebi](../ebi/quickstart.md)-Szenen (`.ebi`) laufen innerhalb des eingeschränkten
Interpreters von Ebi, ohne externe Programme auszuführen.
