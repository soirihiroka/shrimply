# Unfreie Codecs

Linux-, macOS- und Windows-Builds können lokale RED-R3D- (`.r3d`) und Blackmagic-RAW-Clips (`.braw`) über einen isolierten Codec-Worker-Prozess und einen passenden Hersteller-Adapter öffnen. Der Editor behält seinen Standard-FFmpeg-Pfad bei und wird ohne die Hersteller-SDKs gebaut.

## RED R3D und Blackmagic RAW

| Format | Verfügbarkeit | Einrichtung |
| --- | --- | --- |
| RED R3D (`.r3d`) | Linux x86-64 Flatpak, Apple-Silicon-macOS-App, Windows x86-64 ZIP | Wird mit dem Worker-Binary ausgeliefert. Öffne **Einstellungen → Integrationen → Unfreie Codecs**, um die Endbenutzervereinbarung zu prüfen und den Adapter sowie die Laufzeitbibliotheken herunterzuladen, und schalte anschließend die Dekodierung für neue Clips ein oder aus. |
| Blackmagic RAW (`.braw`) und benutzerdefinierte Builds | Build aus dem Quelltext | Baue den Worker und die Hersteller-Adapter mit den Hersteller-SDKs und verweise anschließend `SHRIMPLY_BRAW_WORKER` oder `SHRIMPLY_RED_WORKER` auf die ausführbare Worker-Datei. Siehe [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) für Build-Flags, SDK-Versionen und Paketierungsdetails. |

## Frame-Übertragung

Jeder geöffnete RAW-Clip läuft in seinem eigenen Worker-Prozess. Dekodierte RGB48-CPU-Frames werden über Shared Memory mithilfe ausgeliehener iceoryx2-Samples ohne zusätzliche Kopien übertragen. Unter Linux mit dem optionalen CUDA-Adapter und einem kompatiblen NVIDIA-Renderer können RED-Clips direkt auf der GPU über CUDA IPC dekomprimiert, debayert und an Vulkan übertragen werden.

Die Lizenzbedingungen der Hersteller-SDKs und Laufzeitkomponenten findest du unter [Lizenzen](../../licenses.md#nonfree-sdk-and-codec-terms).
