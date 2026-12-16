# 导入

在桌面端，选择**打开项目**并选取一个项目或时间轴文件，然后选择转换后的 `.shrimp` 项目的保存位置。继续编辑前，请检查导入警告并将转换后的剪辑与原文件进行对比。

## 支持的项目格式

| 编辑器或格式 | 文件 |
| --- | --- |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`、Final Cut Pro 7 XML（`.xml`） |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`、`.fcpxmld`（`Info.fcpxml`）、Final Cut Pro 7 XML（`.xml`） |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`、`.drt`、`.otio`、`.fcpxml`、`.xml` |
| Sony / MAGIX VEGAS Pro | `.veg` |

如果文件选择器将 `.fcpxmld` 包显示为文件夹，请打开其中的 `Info.fcpxml`。

## 导入时的媒体处理

请确保源时间轴路径下引用的媒体文件保持可用。保存导入的项目时，系统会将 MKV 和 WebM 媒体重新封装为 MP4，并保存在新的 `.shrimp` 文件旁。共享同一源文件的片段会共用一个 MP4 文件。请在导入前重新链接丢失的 MKV 或 WebM 文件。其他丢失的文件仍会保留链接，以便在 Shrimply 中重新链接。

要从终端渲染已导入的时间轴，请先在编辑器中打开并将其保存为 `.shrimp` 文件。请参阅 [CLI](cli.md#render-a-project)。

## VEGAS Pro

打开原始 `.veg` 文件，并保留媒体的相对路径。Shrimply 会导入轨道、剪切点、源素材入点和出点以及分组，并将标记转换为评论。请检查播放速度和淡入淡出效果。导入前，请在 VEGAS 中渲染要保留的标题、生成的媒体、嵌套项目和特效。
