# Shrimply 文档

## 编辑器

<span id="run-shrimply"></span><span id="create-a-project"></span><span id="open-a-project"></span>
- [安装](editor/install.md)：在 [Linux](editor/linux.md) 上使用 Flatpak、在 [macOS](editor/macos.md) 上使用 Homebrew、在 [Windows](editor/windows.md) 上使用 WinGet、在 [Android](editor/android.md) 上使用 Obtainium 安装，或在 [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) 试用实验性的 [Web](editor/web.md) 版本（不建议用于实际工作）。
- [工作区](editor/index.md)：预览、检查器、媒体库、根据当前操作自动切换的示波器以及音频电平监测。
- [媒体](editor/media.md)：支持的格式、MKV/WebM 重封装、Krita、Ebi、3D 片段与字幕。
- <span id="build-a-timeline"></span>[时间轴](editor/timeline.md)：轨道、工具栏、拖拽模式、节拍吸附、录制与快捷键预设。
- [转场](editor/transitions.md)：顶部条形手柄、剪辑接缝、取消链接的动态剪辑以及源 A/B 预览。
- [修改器](editor/effects.md)：矢量与栅格阶段、遮罩、缓存烘焙、关键帧与绘制工具。
- <span id="save-and-export"></span>[导出](editor/export.md)、[时间轴交换](editor/interchange.md)、[集成](editor/integrations.md)（包括[本地 AI](editor/integrations/local-ai.md) 和 [Google AI](editor/integrations/google-ai.md)）以及 [CLI](editor/cli.md)。

## Ebi

Ebi（Expression-based Interpreter）是 Shrimply 用于程序化动态图形和属性表达式的语言。

- [快速入门](ebi/quickstart.md)与[语法](ebi/syntax.md)：[变量](ebi/variables.md)、[函数](ebi/functions.md)与[数据类型](ebi/types.md)。
- [布局](ebi/layout.md)：弹性容器、样式工具、滚动、[文本](ebi/layout/text.md)、[代码](ebi/code.md)与[数学公式](ebi/layout/tex.md)。
- [颜色与渐变](ebi/graphics.md)：感知色彩混合、线性渐变、[材质与效果](ebi/graphics/materials-and-effects.md)、[纹理](ebi/graphics/textures.md)与[着色器](ebi/graphics/shaders.md)。
- [元素](ebi/elements.md)与[图表](ebi/charts.md)：路径、图标、图像、视频、2D 与 3D 摄像机以及绘图。
- [动画](ebi/animation.md)、[属性表达式](ebi/expressions.md)、[Ebi CLI](ebi/cli.md) 与[编辑器配置](ebi/editor-setup.md)。

## 服务器

- [服务器](servers/index.md)：何时运行协作服务器或推理服务器。
- [项目服务器](servers/project-server.md)：共享项目、修订历史、同步媒体与实时采集转发。
- [计算服务器](servers/compute-server.md)：语音、OCR、SAM 2 图像分割、3D 摄像机跟踪与视频生成。

## 项目

[参与贡献](contributing.md) · [许可证](licenses.md)
