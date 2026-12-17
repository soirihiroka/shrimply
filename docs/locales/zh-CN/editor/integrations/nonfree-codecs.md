# 非自由编解码器

Linux、macOS 和 Windows 桌面构建版本可以通过独立的后台工作进程解码本地 RED R3D（`.r3d`）和 Blackmagic RAW（`.braw`）素材，无需将专有厂商 SDK 打包到主编辑器二进制文件中。

## 按格式配置

| 格式 | 可用性 | 配置 |
| --- | --- | --- |
| RED R3D (`.r3d`) | Linux x86-64 Flatpak、Apple Silicon macOS 应用、Windows x86-64 构建版本 | 打开 **设置 → 集成 → 非自由编解码器**，查看厂商许可协议，下载适配器和运行时库，并为新片段开启解码。 |
| Blackmagic RAW (`.braw`) 及自定义构建 | 源码构建 | 基于厂商 SDK 构建工作进程和厂商适配器，然后将 `SHRIMPLY_BRAW_WORKER` 或 `SHRIMPLY_RED_WORKER` 指向工作进程可执行文件。有关 SDK 版本和构建标志，请参阅 [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec)。 |

有关厂商 SDK 和运行时许可证条款，请参阅[许可证](../../licenses.md#nonfree-sdk-and-codec-terms)。
