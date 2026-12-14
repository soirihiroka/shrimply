# 编辑

创建一个项目，设置其画布大小和帧率，然后将媒体添加到时间轴上。

## 工作区

**预览**用于展示编辑效果。**时间轴**用于编排剪辑。选中剪辑即可在**检查器**中更改其设置。

## 轨道

| 轨道 | 承载内容 |
| --- | --- |
| 视频 | 视频素材、图像、文本以及生成的视觉内容。上层轨道会覆盖下层轨道。 |
| 音频 | 声音、录音以及生成的语音。 |
| 字幕 | 带时间轴的字幕，可直接渲染或[单独导出](#captions-and-plain-text)。 |
| 评论 | 仅用于时间轴的备注，不会包含在预览和导出中。 |

## 时间轴编辑

- 拖动剪辑可移动位置，拖动边缘可进行修剪。
- 按 <kbd>S</kbd> 键在播放头处分割，或按 <kbd>Q</kbd> 键进行波纹修剪。
- 使用**编组**将相关剪辑作为一个整体移动，或使用**折叠序列**将它们嵌套在时间轴上。

## 媒体与支持格式

将播放头移至所需的起始时间，选中目标轨道，点击该轨道控制区中的
<img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="添加"> **添加**，选择
<img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/document-open-symbolic.svg" alt="导入"> **导入媒体…**
或 **导入字幕…**，或者直接将文件拖放到时间轴上。如果同时选中了多条同类型轨道，文件会添加到所有选中的轨道上。

视频和音频文件只能导入到视频或音频轨道；WebVTT 文件只能导入到字幕轨道。导入 MKV 和 WebM 文件时，系统会先请求确认，然后在源文件所在目录将其无损重新封装为 MP4。已存在的 MP4 文件不会被覆盖。时间轴将使用新生成的 MP4，导入成功后还会弹出对话框询问保留或删除原文件（默认保留；取消或失败时绝不会删除原文件）。

### 支持的格式

| 类型 | 格式 |
| --- | --- |
| 时间轴视频容器 | MP4 和 MOV |
| 需要重新封装的视频输入 | MKV 和 WebM。Shrimply 会将压缩流复制到 MP4 中并插入该文件。若遇到不兼容的编解码器、附件或补充数据包数据（例如 VP9 WebM 透明通道），导入将会失败。 |
| 视频编解码器 | H.264/AVC、H.265/HEVC、AV1、VP8、VP9，以及当前启用 GPU 后端的 FFmpeg 硬件解码器所支持的其他编解码器 |
| 相机 RAW（可选插件） | 通过[非自由编解码器](integrations/nonfree-codecs.md)支持 Blackmagic RAW（`.braw`）和 RED（`.r3d`） |
| 图像与文档 | JPEG、JPEG XL、PNG、WebP、HEIC/HEIF、AVIF、TIFF、BMP、GIF、SVG 和 PDF |
| 音频 | AAC、AIFF、ALAC、FLAC、M4A、MP3、Ogg、Opus 和 WAV |
| 字幕 | WebVTT |
| 分层图像 | PSD 和 Krita |
| 3D 内容 | OBJ、GLB 和 PLY |
| 外部与程序化场景 | [Blender](integrations/blender.md)、[Manim](integrations/manim.md) 和 [Ebi](#ebi-clips) |

视频播放和解码需要受支持的 GPU。请参阅[平台要求](install.md)。如需转换来自其他编辑器的现有时间轴，请参阅[导入](import.md)。

### Ebi 剪辑

将 `.ebi` 文件拖放到视频轨道上（也兼容旧版 `.sanim` 扩展名）。保存脚本、导入的模块或数据文件时会自动刷新剪辑。如果动画变长，请延长剪辑时长。通过
[`reflect(...)`](../ebi/variables.md#reflected-inputs) 公开的值会显示在检查器中。

在 CLI 中，可使用 `shrimply ebi get --help` 和
`shrimply ebi set --help` 查看或修改映射参数。

### 创建与录制媒体

- **创建媒体：**在轨道的空白处使用**添加**。新项目会在下一个剪辑之前停止。语音合成和视频生成需要[计算服务器](../compute-server/install.md)。
- **屏幕录制：**在视频轨道上使用，会打开系统捕获选择器，并在该轨道的下一个剪辑之前停止。
- **麦克风：**在音频轨道上使用，从默认输入设备录制声音。

录制期间播放会继续前进，录制生成的剪辑将从原播放头位置开始。

## 修改器、关键帧与转场

修改器按从上到下的顺序执行。选中剪辑即可在检查器中查看可用修改器。使用**粘贴修改器**可将已复制的修改器堆栈复用到另一个剪辑上。

- **关键帧与动画：**在播放头位置添加关键帧，然后使用关键帧图表调整时间和缓动效果。使用[属性表达式](../ebi/expressions.md)可制作程序化动画。
- **播放：**使用 **选项 → 播放 → 帧率** 限制视觉剪辑及其关键帧属性的更新频率。选择**原生**可保持素材原有的节奏。该限制在预览和导出时均有效，同时关键帧图表仍保留其时间轴计时。在支持的剪辑上，播放面板还提供倍速和重复播放选项。
- **视频修改器：**矢量修改器作用于路径，光栅修改器作用于像素。在两者之间进行转换的修改器会影响其后可以添加哪些修改器。
- **转场：**从视频或音频剪辑的**左上角**或**右上角**向内拖动可添加淡入或淡出，拖动内侧手柄可调整其时长。要在两个剪辑之间添加转场，请点击同一轨道上两个剪辑相连处的**切点顶部**（需先清除各自边缘的淡入淡出），拖动任一外侧手柄可调整时长，或点击该转场并在检查器中编辑设置。

## 导出

<span id="export-types"></span>

### 视频与动画

| 视频编解码器 | 文件类型 | 硬件编码器 | 透明通道 |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC（Linux 和 Windows）、VA-API（Linux 上的 AMD 和 Intel）、VideoToolbox（macOS）、MediaCodec（Android） | 无 |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC（Linux 和 Windows） | 无 |
| VP8 | MKV, WebM, AVI | 仅 CPU | MKV 和 WebM |
| VP9 | MP4, MKV, WebM, AVI | 仅 CPU | MKV 和 WebM |
| ProRes | MOV, MKV, AVI | 仅 CPU | 4444 和 4444 XQ 配置文件 |
| PNG | MOV, MKV, AVI | 仅 CPU | 支持 |
| QuickTime Animation | MOV | 仅 CPU | 支持 |
| FFV1 | MP4, MOV, MKV, AVI | 仅 CPU | 支持 |
| Animated PNG | APNG | 仅 CPU | 支持 |
| GIF | GIF | 仅 CPU | 背景 Alpha 低于 128 |

编码器的可用性取决于您的构建版本和设备。H.264、H.265 和 AV1 也提供软件编码器。当设备支持时，Android 还可以对 H.264 和 H.265 使用软件 MediaCodec 编码器。

### 音频

| 音频编解码器 | 独立音频文件 | 视频容器 |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | 无 | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | 无 | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM（16 位） | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

### 字幕与纯文本

| 格式或选项 | 输出内容 |
| --- | --- |
| **YTT** | YouTube 样式、定位、注音（ruby）和带时间轴的片段。 |
| **ASS** | 样式、定位、旋转和定时显示。竖排文本会转为横排。 |
| **WebVTT** | 强调、注音（ruby）、字幕块内计时、受支持的 CSS 和定位。旋转文本会转为横排。 |
| **SRT** | 文本和强调。注音（ruby）会变为 `base (annotation)`。 |
| **TXT** | 带换行符的字幕文本，字幕之间以空行分隔。 |
| **轨道** | 合并已启用的轨道，或按轨道分别导出为 `name-track-N.extension` 文件。空字幕会被跳过。 |

<span id="command-line-rendering"></span>
有关无头终端渲染，请参阅 [CLI](cli.md#render-a-project)。
