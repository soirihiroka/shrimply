# Cài đặt Trình chỉnh sửa

Cài đặt Shrimply bằng trình quản lý gói trên nền tảng của bạn để nhận cập nhật
tự động, hoặc dùng thử [trình chỉnh sửa web](https://shrimply.pages.dev/editor/)
thử nghiệm trong trình duyệt (không khuyến nghị cho công việc thực tế):

| Nền tảng | Cài đặt hoặc mở | Yêu cầu | Backend GPU và video |
| --- | --- | --- | --- |
| [Linux](linux.md) | Flatpak | Linux x86-64, PipeWire hoặc PulseAudio | Vulkan 1.3 (NVDEC/NVENC trên NVIDIA, VA-API trên AMD và Intel) |
| [macOS](macos.md) | Homebrew hoặc ZIP | macOS 15 trở lên, Apple Silicon hoặc Intel | Metal và VideoToolbox |
| [Windows](windows.md) | WinGet | Windows 10 trở lên (x86-64), GPU NVIDIA | Vulkan và NVDEC/NVENC |
| [Android](android.md) | Obtainium | Android 13 trở lên, ARM 64-bit (`arm64-v8a`) | Vulkan 1.1 và MediaCodec |
| [Web (Thử nghiệm)](web.md) | [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) | Trình duyệt hỗ trợ WebGPU và WebCodecs | WebGPU và WebCodecs |
