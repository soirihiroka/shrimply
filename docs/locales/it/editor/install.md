# Installazione dell'editor

Installa Shrimply con il gestore pacchetti della tua piattaforma per ricevere
aggiornamenti automatici, oppure prova l'[editor web](https://shrimply.pages.dev/editor/)
sperimentale nel tuo browser (non consigliato per lavoro reale):

| Piattaforma | Installa o apri | Requisiti | Backend GPU e video |
| --- | --- | --- | --- |
| [Linux](linux.md) | Flatpak | Linux x86-64, PipeWire o PulseAudio | Vulkan 1.3 (NVDEC/NVENC su NVIDIA, VA-API su AMD e Intel) |
| [macOS](macos.md) | Homebrew o ZIP | macOS 15 o successivo, Apple Silicon o Intel | Metal e VideoToolbox |
| [Windows](windows.md) | WinGet | Windows 10 o successivo (x86-64), GPU NVIDIA | Vulkan e NVDEC/NVENC |
| [Android](android.md) | Obtainium | Android 13 o successivo, ARM a 64 bit (`arm64-v8a`) | Vulkan 1.1 e MediaCodec |
| [Web (Sperimentale)](web.md) | [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) | Browser con WebGPU e WebCodecs | WebGPU e WebCodecs |
