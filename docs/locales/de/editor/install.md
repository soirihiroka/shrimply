# Installation des Editors

Installiere Shrimply über den Paketmanager deiner Plattform für automatische
Updates oder probiere den experimentellen [Web-Editor](https://shrimply.pages.dev/editor/)
im Browser aus (nicht für produktive Arbeit empfohlen):

| Plattform | Installieren oder öffnen | Voraussetzungen | GPU- und Video-Backend |
| --- | --- | --- | --- |
| [Linux](linux.md) | Flatpak | x86-64-Linux, PipeWire oder PulseAudio | Vulkan 1.3 (NVDEC/NVENC auf NVIDIA, VA-API auf AMD und Intel) |
| [macOS](macos.md) | Homebrew oder ZIP | macOS 15 oder neuer, Apple Silicon oder Intel | Metal und VideoToolbox |
| [Windows](windows.md) | WinGet | Windows 10 oder neuer (x86-64), NVIDIA-GPU | Vulkan und NVDEC/NVENC |
| [Android](android.md) | Obtainium | Android 13 oder neuer, 64-Bit-ARM (`arm64-v8a`) | Vulkan 1.1 und MediaCodec |
| [Web (Experimentell)](web.md) | [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) | Browser mit WebGPU und WebCodecs | WebGPU und WebCodecs |
