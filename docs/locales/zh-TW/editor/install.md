# 編輯器安裝

使用您平台的套件管理員安裝 Shrimply 以取得自動更新，或在瀏覽器中試用實驗性的 [Web 編輯器](https://shrimply.pages.dev/editor/)（不建議用於實際工作）：

| 平台 | 安裝或開啟 | 系統需求 | GPU 與影片後端 |
| --- | --- | --- | --- |
| [Linux](linux.md) | Flatpak | x86-64 Linux、PipeWire 或 PulseAudio | Vulkan 1.3（NVIDIA 使用 NVDEC/NVENC，AMD 與 Intel 使用 VA-API） |
| [macOS](macos.md) | Homebrew 或 ZIP | macOS 15 或更新版本、Apple Silicon 或 Intel | Metal 與 VideoToolbox |
| [Windows](windows.md) | WinGet | Windows 10 或更新版本（x86-64）、NVIDIA GPU | Vulkan 與 NVDEC/NVENC |
| [Android](android.md) | Obtainium | Android 13 或更新版本、64 位元 ARM（`arm64-v8a`） | Vulkan 1.1 與 MediaCodec |
| [Web（實驗性）](web.md) | [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) | 支援 WebGPU 與 WebCodecs 的瀏覽器 | WebGPU 與 WebCodecs |
