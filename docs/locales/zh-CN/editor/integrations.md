# 集成

可在**设置 → 集成**中配置外部应用、AI 后端、摄影机 RAW 解码器和代码补全（如需将 `shrimply` 和 `ebi` 安装到 `PATH`，请参阅 [CLI](cli.md)）：

- [粘贴媒体链接](media.md#pasting-media-links)支持通过 yt-dlp 从 YouTube 和 X 导入，或导入 Pixabay 直接文件链接。
- [Blender](integrations/blender.md)：直接在视频轨道上渲染 `.blend` 场景，并在检查器中选择场景、视图层和摄影机（仅限本地桌面项目；不兼容 [Project Server](../servers/project-server.md)）。
- [Manim](integrations/manim.md)：在时间轴上运行 ManimGL Python 场景，并将参数暴露为检查器控件（仅限本地桌面项目；不兼容 [Project Server](../servers/project-server.md)）。
- [非自由编解码器](integrations/nonfree-codecs.md)：在桌面端解码 RED R3D（`.r3d`）和 Blackmagic RAW（`.braw`）片段。
- [本地 AI](integrations/local-ai.md)：通过自托管的[推理服务器](../servers/compute-server.md)实现语音转写与合成、声音转换、视频和音频生成、SAM 2 分割、3D 摄影机跟踪以及预览 OCR。
- [Google AI](integrations/google-ai.md)：使用 Google AI API 密钥进行云端视频和音频生成。
- [GitHub Copilot](integrations/copilot.md)：在源码编辑器中为[属性表达式](../ebi/expressions.md)和 `.ebi` 文件提供行内补全。

## 来源信任

Blender 和 Manim 文件会以你的用户账户执行代码，因此 Shrimply 在检查或渲染不受信任的路径之前会请求批准：

- **信任 N 个文件** 会在后续编辑中批准这些确切的文件路径。
- **信任 N 个文件夹** 会批准这些文件夹下的所有内容，包括新建的文件。

授权记录保存在 **设置 → 信任**（受信任来源）中，而非 `.shrimplydb` 项目文件内；将文件移出受信任路径后会再次弹出提示。信任适用于该文件导入或运行的任何内容。这并非沙盒环境，因此请仅批准你控制或信任的文件。

[Ebi](../ebi/quickstart.md)（`.ebi`）场景在 Ebi 的受限解释器内运行，不会执行外部程序。
