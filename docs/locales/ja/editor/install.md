# エディターのインストール

自動アップデートを利用するにはお使いのプラットフォームのパッケージマネージャーで Shrimply をインストールするか、ブラウザーで直接 [Web エディター](https://shrimply.pages.dev/editor/)を開いてください。

| プラットフォーム | インストールまたは起動 | 要件 | GPU およびビデオバックエンド |
| --- | --- | --- | --- |
| [Linux](linux.md) | Flatpak | x86-64 Linux、PipeWire または PulseAudio | Vulkan 1.3（NVIDIA は NVDEC/NVENC、AMD と Intel は VA-API） |
| [macOS](macos.md) | Homebrew または ZIP | macOS 15 以降、Apple Silicon または Intel | Metal および VideoToolbox |
| [Windows](windows.md) | WinGet | Windows 10 以降（x86-64）、NVIDIA GPU | Vulkan および NVDEC/NVENC |
| [Android](android.md) | Obtainium | Android 13 以降、64 ビット ARM（`arm64-v8a`） | Vulkan 1.1 および MediaCodec |
| [Web](web.md) | [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) | WebGPU および WebCodecs 対応ブラウザー | WebGPU および WebCodecs |
