# Instalação do editor

Instale o Shrimply com o gerenciador de pacotes da sua plataforma para receber
atualizações automáticas, ou experimente o [editor web](https://shrimply.pages.dev/editor/)
experimental no seu navegador (não recomendado para trabalho real):

| Plataforma | Instalar ou abrir | Requisitos | Backend de GPU e vídeo |
| --- | --- | --- | --- |
| [Linux](linux.md) | Flatpak | Linux x86-64, PipeWire ou PulseAudio | Vulkan 1.3 (NVDEC/NVENC na NVIDIA, VA-API na AMD e Intel) |
| [macOS](macos.md) | Homebrew ou ZIP | macOS 15 ou posterior, Apple Silicon ou Intel | Metal e VideoToolbox |
| [Windows](windows.md) | WinGet | Windows 10 ou posterior (x86-64), GPU NVIDIA | Vulkan e NVDEC/NVENC |
| [Android](android.md) | Obtainium | Android 13 ou posterior, ARM de 64 bits (`arm64-v8a`) | Vulkan 1.1 e MediaCodec |
| [Web (Experimental)](web.md) | [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) | Navegador com WebGPU e WebCodecs | WebGPU e WebCodecs |
