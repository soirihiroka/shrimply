# 编辑器安装

使用你所在平台的包管理器安装 Shrimply 以获取自动更新，或在浏览器中试用实验性的 [Web 编辑器](https://shrimply.pages.dev/editor/)（不建议用于实际工作）：

| 平台 | 安装或打开 | 系统要求 | GPU 与视频后端 |
| --- | --- | --- | --- |
| [Linux](linux.md) | Flatpak | x86-64 Linux、PipeWire 或 PulseAudio | Vulkan 1.3（NVIDIA 使用 NVDEC/NVENC，AMD 和 Intel 使用 VA-API） |
| [macOS](macos.md) | Homebrew 或 ZIP | macOS 15 或更高版本、Apple Silicon 或 Intel | Metal 与 VideoToolbox |
| [Windows](windows.md) | WinGet | Windows 10 或更高版本（x86-64）、NVIDIA GPU | Vulkan 与 NVDEC/NVENC |
| [Android](android.md) | Obtainium | Android 13 或更高版本、64 位 ARM（`arm64-v8a`） | Vulkan 1.1 与 MediaCodec |
| [Web（实验性）](web.md) | [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) | 支持 WebGPU 和 WebCodecs 的浏览器 | WebGPU 与 WebCodecs |
