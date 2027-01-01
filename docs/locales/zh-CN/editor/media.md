# 媒体

## 添加文件与支持格式

将文件拖放到[时间轴](timeline.md)或媒体库，或选中轨道后选择**添加 → 导入媒体…**（在字幕轨道上为**导入字幕…**）。视频和音频文件会添加到视频或音频轨道；WebVTT 文件会添加到字幕轨道。

### 粘贴媒体链接

在桌面端，可将 YouTube 或 X（Twitter）视频链接或 Pixabay 直接文件链接粘贴到时间轴上。**粘贴文本**会在播放头处插入原始文本；**粘贴媒体**会在该位置导入单个文件，并在媒体库的**源 URL** 中记录公开链接。共享项目会通过常规同步上传导入的文件。

- **YouTube 和 X** 使用 PATH 中的 [yt-dlp 可执行文件](https://github.com/yt-dlp/yt-dlp#installation)。如需指定安装路径，请在**设置 → 集成 → yt-dlp** 中输入其绝对路径。Flatpak 版本使用宿主机上的安装。请安装 FFmpeg 以合并音视频。如需完整的 YouTube 支持，请安装 [yt-dlp-ejs 及受支持的运行时](https://github.com/yt-dlp/yt-dlp/wiki/EJS)（如 Deno 或 Node.js）；官方 yt-dlp 可执行文件已内置 yt-dlp-ejs。Shrimply 会忽略个人 yt-dlp 配置文件，并导入单个录制视频。
- **Pixabay** 支持 `cdn.pixabay.com` 上的直接媒体文件以及 `pixabay.com/get/` 下的下载链接。无法将 Pixabay 详情页作为媒体导入。

每次粘贴 YouTube 或 X 媒体时，Shrimply 都会调用已安装的 yt-dlp。如果网站接口发生变化，请使用安装时所用的包管理器[更新 yt-dlp](https://github.com/yt-dlp/yt-dlp#update)，或对官方独立二进制文件运行 `yt-dlp -U`，无需更换 Shrimply 版本。

### MKV 与 WebM 重封装

你可以直接将 MKV 和 WebM 文件添加到时间轴。从其他编辑器[导入时间轴](interchange.md)时，Shrimply 会将媒体流无损复制到兼容的 MP4 或 MKV 文件中，原文件保持不变。如果复制会导致轨道、Alpha 通道或补充数据包丢失，导入将中止。

### 支持的格式

| 类别 | 格式 |
| --- | --- |
| 时间轴视频容器 | MP4、MOV、MKV、WebM |
| 视频编解码器 | H.264/AVC、H.265/HEVC、AV1、VP8、VP9 以及你的 GPU 后端 FFmpeg 硬件解码器支持的编解码器 |
| 相机 RAW（桌面端附加组件） | 通过[非自由编解码器](integrations/nonfree-codecs.md)支持的 RED R3D（`.r3d`）和 Blackmagic RAW（`.braw`） |
| 图像与文档 | JPEG、JPEG XL、PNG、WebP、HEIC/HEIF、AVIF、TIFF、BMP、GIF、SVG 和 PDF |
| 分层画作 | Photoshop（`.psd`）和 Krita（`.kra`，静态或动画） |
| 音频 | AAC、AIFF、ALAC、FLAC、M4A、MP3、Ogg、Opus 和 WAV |
| 字幕 | WebVTT（`.vtt`） |
| 3D 内容 | OBJ、GLB、PLY 和 3D Gaussian Splatting |
| 程序化与外部场景 | [Ebi](#ebi-clips)（`.ebi` / `.sanim`）、[Blender](integrations/blender.md)（`.blend`）和 [Manim](integrations/manim.md)（`.py`） |

要转换其他视频剪辑软件的项目，请参阅[导入](interchange.md)。要了解生成的语音、视频和音频剪辑，请参阅[本地 AI](integrations/local-ai.md) 与 [Google AI](integrations/google-ai.md)。

## Krita 与分层图像

PSD 和 `.kra` 剪辑会在检查器中提供逐层可见性开关。动画 `.kra` 文件会使用 Krita 中保存的帧率和播放范围（包括最后一帧）：

- 在检查器中打开 **Krita → 模式**，可在**视频**（播放逐帧画稿、不透明度关键帧和动画自由变换蒙版）与**单帧**（冻结保存文件时处于活动状态的帧与变换蒙版，同时保留剪辑时长和图层开关）之间切换。
- Krita 中的音频链接会被忽略（请将配乐文件单独导入音频轨道）。不支持弯曲（warp）、笼式变形（cage）、液化（liquify）和网格（mesh）蒙版。

## Ebi 剪辑

将 `.ebi` 文件拖放到视频轨道上，或通过**媒体库 → + → 新建 Ebi 文件**创建内嵌脚本（也兼容旧版 `.sanim` 文件）。保存脚本、导入的模块或数据文件时会自动重新加载剪辑：

- 使用 [`reflect(...)`](../ebi/variables.md#reflected-inputs) 声明的值会在检查器的“效果”中显示为控件，而 `export` / `sig` 值会在 Signals 下跨剪辑连接（也可通过 `shrimply ebi get` 与 `shrimply ebi set` 操作）。
- 在检查器中切换到**源文件**即可编辑脚本（并切换**预览**以播放独立场景），或打开[示波器](index.md#scopes-and-audio-monitor)检查实时 Ebi 元素树并在画布上拾取元素。
- 命名的 [`wait_until("cue", at=...)`](../ebi/animation.md#sync-with-narration) 提示点会沿剪辑底边显示。在时间轴上水平拖动提示标记（或在检查器中编辑时间戳），即可将停顿重新对齐到旁白，而不会移动后续提示点。

## 3D 内容

将 `.obj`、`.glb`、`.ply` 或 3D 高斯泼溅（3D Gaussian Splatting）文件导入视频轨道，或通过**添加 → 添加片段… → 3D场景**创建空白场景。在 `.obj` 场景中，可通过 [3D 场景修改器](effects.md#modifier-catalog)添加灯光、地面平面和 3D 基础几何体。如需将 3D 摄影机匹配到另一轨道上的实拍素材，请参阅 [3D 摄影机跟踪](integrations/local-ai.md#segmentation-tracking-and-ocr)。

选中 3D 场景片段并打开**渲染风格 → 场景渲染器**，选择 Shrimply 在预览和导出时的场景绘制方式。默认为**光线追踪**，支持所有摄影机类型、环境光、地面平面、阴影、反射以及 PBR、卡通（Toon）和深度（Depth）着色器。

使用透视或正交摄影机时，可选择**光栅化**以渲染带深度测试的网格、3D 形状和 3D 文本。该模式使用漫反射光照、顶点颜色和基础颜色纹理。对于跟踪摄影机，整个片段的投影方式必须保持为透视。切换回**光线追踪**即可恢复之前保存的光线追踪设置。

## 字幕

添加字幕轨道并拖入 `.vtt` 文件（**添加 → 导入字幕…**）、手动创建字幕条，或使用[本地 AI 语音转文本](integrations/local-ai.md#speech-and-voice)转录音频轨道：

- 选中字幕剪辑，即可在**文本**中编辑文字内容和书写方向（横排、竖排 RTL、竖排 LTR、旋转 LTR、旋转 RTL）。
- 在**效果**中切换单个剪辑的布局与外观覆盖（字体、缩放、文字/背景颜色以及描边样式）。
- 在**设置 → 外观**中设置项目级字幕字号与背景，在**轨道**中设置轨道语言标签，在[导出](export.md#captions-and-plain-text)中设置字幕输出选项。
