# Unfreie Codecs

Desktop-Builds unter Linux, macOS und Windows können lokales RED-R3D- (`.r3d`)
und Blackmagic-RAW-Material (`.braw`) über einen isolierten Worker-Prozess
dekodieren, ohne proprietäre Hersteller-SDKs in das Haupt-Binary des Editors
einzubinden.

## Einrichtung nach Format

| Format | Verfügbarkeit | Einrichtung |
| --- | --- | --- |
| RED R3D (`.r3d`) | Linux x86-64 Flatpak, Apple-Silicon-macOS-App, Windows x86-64-Build | Öffne **Einstellungen → Integrationen → Unfreie Codecs**, prüfe die Hersteller-Lizenzvereinbarung, lade den Adapter und die Laufzeitbibliotheken herunter und schalte die Dekodierung für neue Clips ein. |
| Blackmagic RAW (`.braw`) und benutzerdefinierte Builds | Build aus dem Quelltext | Baue den Worker und die Hersteller-Adapter gegen die Hersteller-SDKs und verweise anschließend `SHRIMPLY_BRAW_WORKER` oder `SHRIMPLY_RED_WORKER` auf die ausführbare Worker-Datei. Siehe [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) für SDK-Versionen und Build-Flags. |

Die Lizenzbedingungen der Hersteller-SDKs und Laufzeitkomponenten findest du
unter [Lizenzen](../../licenses.md#nonfree-sdk-and-codec-terms).
