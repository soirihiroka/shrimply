# Web（实验性）

Web 编辑器处于实验阶段，不建议用于实际工作。正式项目请使用原生版本。

## 系统要求

- 已启用 WebGPU、WebCodecs 和硬件加速的桌面浏览器（例如 Chrome 或 Edge）。

## 在浏览器中打开

打开 [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/)（Tumbleweed）或 [dev.shrimply.pages.dev/editor](https://dev.shrimply.pages.dev/editor/)（Dev），无需安装即可在浏览器中试用 Shrimply。

如需在多 GPU 系统上优先使用独立 GPU 或集成 GPU，请打开 **设置 → 性能**，更改 WebGPU 电源首选项（高性能、浏览器默认或低功耗），然后重新加载标签页。

## 保存项目

- **当前浏览器**（默认）会将项目保存在当前浏览器配置文件中，方便你在下次访问时重新打开。清除站点数据会删除保存在浏览器中的项目。
- **本地文件**可在支持原生文件访问的浏览器中直接读写磁盘上的 `.shrimp` 文件。
- **项目服务器**可在 **设置 → 服务器 → 项目服务器** 连接到[项目服务器](../servers/project-server.md)后打开共享项目。

选择 **另存为** 可将 `.shrimp` 备份副本下载到磁盘，并请保留你的源媒体文件，以便在更换浏览器或设备时重新链接。

## 仅限桌面版的功能

- 外部进程工具（[Blender](integrations/blender.md)、[Manim](integrations/manim.md)、[非自由编解码器](integrations/nonfree-codecs.md)、[GitHub Copilot](integrations/copilot.md)、[CLI](cli.md) 以及 **移除静音片段**）需要安装桌面版。
- 浏览器 WebCodecs 视频编码器不支持导出带透明通道的视频轨道（如需透明背景请使用 GIF 或 APNG，或在桌面版中导出）。
