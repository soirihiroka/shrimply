# 集成

在 **设置 → 集成** 中配置外部应用、AI 后端、相机 RAW 解码器和代码补全（如需将 `shrimply` 和 `ebi` 安装到 `PATH`，请参阅 [CLI](cli.md)）：

- [Blender](integrations/blender.md)：直接在视频轨道上渲染 `.blend` 场景，并在检查器中选择场景、视图层和摄像机。
- [Manim](integrations/manim.md)：在时间轴上运行 ManimGL Python 场景，并将参数公开为检查器控件。
- [非自由编解码器](integrations/nonfree-codecs.md)：在桌面端解码 RED R3D（`.r3d`）和 Blackmagic RAW（`.braw`）片段。
- [本地 AI](integrations/local-ai.md)：通过自托管[推理服务器](../servers/compute-server.md)提供语音转文字与语音合成、声音转换、视频和音频生成、SAM 2 分割、3D 相机追踪以及预览 OCR。
- [Google AI](integrations/google-ai.md)：使用 Google AI API 密钥进行云端视频和音频生成。
- [GitHub Copilot](integrations/copilot.md)：在源码编辑器中为[属性表达式](../ebi/expressions.md)和 `.ebi` 文件提供行内补全。

## 来源信任

Blender 和 Manim 文件会以你的用户账户执行代码，因此 Shrimply 在检查或渲染不受信任的路径之前会请求批准：

- **信任 N 个文件** 会在后续编辑中批准这些确切的文件路径。
- **信任 N 个文件夹** 会批准这些文件夹下的所有内容，包括新建的文件。

授权记录保存在 **设置 → 信任**（受信任来源）中，而非 `.shrimp` 项目文件内；将文件移出受信任路径后会再次弹出提示。信任适用于该文件导入或运行的任何内容。这并非沙盒环境，因此请仅批准你控制或信任的文件。

[Ebi](../ebi/quickstart.md)（`.ebi`）场景在 Ebi 的受限解释器内运行，不会执行外部程序。
