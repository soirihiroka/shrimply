# Blender

Auf dem Desktop nutzt Shrimply eine lokale Blender-Installation, um
`.blend`-Dateien direkt auf der Zeitleiste zu untersuchen und zu rendern.
Blender-Quellen müssen vor der Prüfung oder dem Rendern freigegeben werden;
siehe [Vertrauenswürdige Quellen](../integrations.md#source-trust).

Blender-Szenen funktionieren nur in lokalen Desktop-Projekten und sind nicht mit geteilten [Project Server](../../servers/project-server.md)-Projekten oder dem [Web-Editor](../web.md) kompatibel. Da Blender lokal ausgeführt wird und `.blend`-Dateien von externen Texturen, verknüpften Bibliotheken und anderen Dateien außerhalb des Projektservers abhängen können, rendere Blender-Szenen als Mediendateien, bevor du sie einem geteilten Projekt hinzufügst.

## Einrichtung

Unter macOS prüft Shrimply standardmäßig
`/Applications/Blender.app/Contents/MacOS/Blender`. Um eine andere Installation
auszuwählen (oder Blender unter Linux und Windows einzurichten), öffne
**Einstellungen → Integrationen**, klicke unter Blender auf **Auswählen…** und
wähle die ausführbare Datei von Blender aus. Die gewählte Blender-Version muss
deine `.blend`-Datei unterstützen (einschließlich komprimierter
`.blend`-Dateien).

## Eine Szene auf der Zeitleiste verwenden

Ziehe eine `.blend`-Datei auf eine Videospur oder wähle **Hinzufügen → Medien
importieren…**. Wähle den Clip aus, um Szene, Ansichtsebene, Kamera und
Vorschaueinstellungen im Inspektor festzulegen.
