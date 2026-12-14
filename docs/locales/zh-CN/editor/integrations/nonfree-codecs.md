# 非自由编解码器

Linux、macOS 和 Windows 构建版本可以通过独立的编解码器工作进程及匹配的厂商适配器打开本地 RED R3D（`.r3d`）和 Blackmagic RAW（`.braw`）片段。编辑器保留了标准 FFmpeg 路径，且构建时不包含厂商 SDK。

## RED R3D 和 Blackmagic RAW

| 格式 | 可用性 | 配置 |
| --- | --- | --- |
| RED R3D (`.r3d`) | Linux x86-64 Flatpak、Apple Silicon macOS 应用、Windows x86-64 ZIP | 随附工作进程二进制文件。打开 **设置 → 集成 → 非自由编解码器** 查看最终用户协议并下载适配器和运行时库，然后针对新片段开启或关闭解码。 |
| Blackmagic RAW (`.braw`) 及自定义构建 | 源码构建 | 使用厂商 SDK 构建工作进程和厂商适配器，然后将 `SHRIMPLY_BRAW_WORKER` 或 `SHRIMPLY_RED_WORKER` 指向该工作进程可执行文件。有关构建标志、SDK 版本和打包详情，请参阅 [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec)。 |

## 帧传输

每个打开的 RAW 片段都在各自的工作进程中运行。解码后的 RGB48 CPU 帧通过借用的 iceoryx2 样本在共享内存中传输，无需额外拷贝。在配备可选 CUDA 适配器和兼容 NVIDIA 渲染器的 Linux 上，RED 片段可以通过 CUDA IPC 直接在 GPU 上解压和去马赛克，并传输至 Vulkan。

有关厂商 SDK 和运行时许可证条款，请参阅[许可证](../../licenses.md#nonfree-sdk-and-codec-terms)。
