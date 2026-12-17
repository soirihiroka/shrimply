# 导出

点击顶栏中的**导出**（<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>），可将时间轴渲染为视频、动画、音频或字幕文件。

## 可编辑的时间线

在桌面版中，从**导出 → 文件类型**选择时间线格式。请将源文件与时间线一起保存，移动后需重新链接。

导出剪辑和本地媒体链接。不含效果、标题、字幕和嵌套序列。

- **Final Cut Pro 7 XML** (`.xml`) — Adobe Premiere Pro, DaVinci Resolve
- **Final Cut Pro XML** (`.fcpxml`) — Final Cut Pro
- **OpenTimelineIO** (`.otio`) — DaVinci Resolve, Kdenlive
- **CMX 3600 EDL** (`.edl`) — 仅导出画面剪辑。请只启用一条视频轨道。不含音频和效果。

<span id="export-types"></span>

## 视频与动画

除 GIF、Animated PNG、PNG、QuickTime Animation 和 FFV1 之外，所有视频编解码器均要求画布宽度和高度为偶数（可被 2 整除）。

| 视频编解码器 | 容器 | 硬件编码器 | 透明通道 |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC（Linux 和 Windows）、VA-API（Linux 上的 AMD 和 Intel）、VideoToolbox（macOS）、MediaCodec（Android）、WebCodecs（Web） | 无 |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC（Linux 和 Windows）、WebCodecs（Web） | 无 |
| VP8 | MKV, WebM, AVI | CPU（以及受支持环境下的 WebCodecs） | MKV 和 WebM（桌面端） |
| VP9 | MP4, MKV, WebM, AVI | CPU（以及受支持环境下的 WebCodecs） | MKV 和 WebM（桌面端） |
| ProRes | MOV, MKV, AVI | 仅 CPU | 4444 和 4444 XQ 配置文件 |
| PNG | MOV, MKV, AVI | 仅 CPU | 支持 |
| QuickTime Animation | MOV | 仅 CPU | 支持 |
| FFV1 | MP4, MOV, MKV, AVI | 仅 CPU | 支持 |
| Animated PNG | APNG | 仅 CPU | 支持 |
| GIF | GIF | 仅 CPU | 背景 Alpha 低于 `128` |

桌面端还为 H.264、H.265 和 AV1 提供 CPU 后备编码器；Android 在设备提供支持时也可回退到软件 MediaCodec 编码器。在 [Web 编辑器](web.md)中，导出对话框会在编码前对照浏览器的 WebCodecs 能力校验分辨率与帧率。

### 单帧导出

若要在不打开导出对话框的情况下截取当前播放头位置的静态 PNG 图像，请右键点击时间轴上的视频剪辑或视频轨道，并选择**复制帧**或**保存帧…**。

## 音频

要直接导出选中的音频剪辑，请在时间轴上右键点击它们并选择**导出音频…**，或在主**导出**对话框中选择纯音频格式：

| 音频编解码器 | 独立音频文件 | 视频容器 |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | 无 | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | 无 | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM（16 位） | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

## 字幕与纯文本

视频容器可直接内嵌字幕流（MP4/MOV 中为 `MOV_TEXT`，WebM 中为 `WebVTT`，MKV 中为 `SubRip`），也可以导出独立的字幕文件：

| 格式或选项 | 输出内容 |
| --- | --- |
| YTT | YouTube 样式、定位、注音（ruby）与带时间轴的片段。 |
| ASS | 样式、定位、旋转与定时显示（竖排文本会转为横排）。 |
| WebVTT | 强调、注音、字幕块内计时、受支持的 CSS 与定位（旋转文本会转为横排）。 |
| SRT | 文本与强调（注音会变为 `base (annotation)`）。 |
| TXT | 带换行符且字幕条之间以空行分隔的纯文本。 |
| 轨道 | 将已启用的轨道合并为一个文件，或按轨道分别导出为 `name-track-N.ext`（空字幕条会被跳过）。 |

<span id="command-line-rendering"></span>
有关无头终端渲染，请参阅 [CLI](cli.md#render-a-project)。
