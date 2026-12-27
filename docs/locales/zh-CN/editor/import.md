# 导入

在桌面端，选择**打开项目**，选取来自其他视频编辑器的项目或时间轴文件，然后选择转换后的 `.shrimp` 项目的保存位置。继续编辑前，请查看转换警告并将时间轴与原剪辑进行对比。

## 支持的项目和时间轴格式

| 编辑器或格式 | 支持的文件 |
| --- | --- |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`、Final Cut Pro 7 XML（`.xml`） |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`、`.fcpxmld`（`Info.fcpxml`）、Final Cut Pro 7 XML（`.xml`） |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`、`.drt`、`.otio`、`.fcpxml`、`.xml` |
| [VEGAS Pro](import/vegas.md) | `.veg` |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |

如果文件选择器将 `.fcpxmld` 包作为文件夹打开，请选择其中的 `Info.fcpxml`。

## 导入时的媒体处理

请将引用的媒体文件保留在源时间轴记录的路径中（在不同设备之间移动项目时，请保持相同的相对文件夹结构）。保存时，Shrimply 会将每个 MKV 或 WebM 源文件的媒体流复制到项目所在文件夹，每个源文件只复制一次，无需重新编码。优先使用 MP4，VP8 等需要 Matroska 的格式使用 MKV。缺失的媒体可以稍后重新链接。

要从终端渲染已导入的时间轴，请先在编辑器中打开并将其保存为 `.shrimp`；请参阅 [CLI](cli.md#render-a-project)。
