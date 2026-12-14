# Blender

Auf dem Desktop nutzt Shrimply eine lokal installierte Kopie von Blender, um `.blend`-Dateien zu lesen und zu rendern. Unter macOS ist der Standardpfad zur ausführbaren Datei `/Applications/Blender.app/Contents/MacOS/Blender`. Um eine andere Installation zu verwenden oder Blender auf anderen Plattformen einzurichten, öffne das Anwendungsmenü und wähle Einstellungen → Integrationen. Klicke unter **Blender** auf **Auswählen…** und wähle die ausführbare Datei von Blender aus. Shrimply prüft die ausgewählte Datei und merkt sie sich für zukünftige Projekte.

Blender liest die Dateimetadaten direkt, einschließlich komprimierter `.blend`-Dateien. Die eingerichtete Blender-Installation muss die Version der Datei unterstützen. Der Import meldet einen Fehler, wenn Blender die Datei nicht öffnen kann.

Nachdem du Blender ausgewählt hast, importiere eine `.blend`-Datei über Hinzufügen → Medien importieren… auf eine Videospur oder ziehe sie direkt auf die Zeitleiste. Wähle das Objekt aus, um Szene, Ansichtsebene, Kamera und Vorschaueinstellungen im Inspektor festzulegen.

Blender-Quellen müssen vor der Metadatenprüfung oder dem Rendern freigegeben werden. Unter [Quellenvertrauen](../integrations.md#source-trust) findest du die Vertrauenseinstellungen für Dateien und Ordner.
