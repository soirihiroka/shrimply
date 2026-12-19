# Instalación del editor

Instala Shrimply con el gestor de paquetes de tu plataforma para recibir
actualizaciones automáticas, o prueba el [editor web](https://shrimply.pages.dev/editor/)
experimental en tu navegador (no recomendado para trabajo real):

| Plataforma | Instalar o abrir | Requisitos | Backend de GPU y vídeo |
| --- | --- | --- | --- |
| [Linux](linux.md) | Flatpak | Linux x86-64, PipeWire o PulseAudio | Vulkan 1.3 (NVDEC/NVENC en NVIDIA, VA-API en AMD e Intel) |
| [macOS](macos.md) | Homebrew o ZIP | macOS 15 o posterior, Apple Silicon o Intel | Metal y VideoToolbox |
| [Windows](windows.md) | WinGet | Windows 10 o posterior (x86-64), GPU NVIDIA | Vulkan y NVDEC/NVENC |
| [Android](android.md) | Obtainium | Android 13 o posterior, ARM de 64 bits (`arm64-v8a`) | Vulkan 1.1 y MediaCodec |
| [Web (Experimental)](web.md) | [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) | Navegador con WebGPU y WebCodecs | WebGPU y WebCodecs |
