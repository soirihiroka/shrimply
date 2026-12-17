# Google AI

配置 Google AI API 密钥，即可在不自建本地[计算服务器](../../servers/compute-server.md)的情况下运行云端视频生成和音频生成片段。有关自托管的语音、分割、3D 相机追踪、OCR 和本地生成，请参阅[本地 AI](local-ai.md)。

## 配置 API 密钥

打开 **设置 → 集成 → Google AI** 并粘贴 Google AI API 密钥，或在启动 Shrimply 前设置 `GEMINI_API_KEY` 环境变量。配置密钥后，Shrimply 会自动查询可用的 Google AI 视频和音频生成模型。

## 视频和音频生成

在视频或音频轨道上，选择 **添加 → 添加片段… → 视频生成** 或 **音频生成**。在检查器的“效果”标签页中选择一个 Google AI 模型，输入提示词和任意参考媒体片段，然后点击 **生成**（**重新生成**会替换已生成的片段）。
