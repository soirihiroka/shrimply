# 集成

Shrimply 支持在**设置 → 集成**中配置以下外部应用、编解码器和开发工具：

- **[Blender](integrations/blender.md)** — 直接在时间轴上渲染 `.blend` 场景。
- **[Manim](integrations/manim.md)** — 运行 ManimGL Python 场景并在检查器中公开参数。
- **[非自由编解码器](integrations/nonfree-codecs.md)** — 解码 Blackmagic RAW（`.braw`）和 RED（`.r3d`）剪辑。
- **[GitHub Copilot](integrations/copilot.md)** — 为代码标签页中的属性表达式和独立 Ebi 文件提供内联建议。
- **[CLI](cli.md)** — 将 `shrimply` 和 `ebi` 命令安装到您的 `PATH` 中。

## 来源信任

Blender 和 Manim 文件可能会以您的用户身份执行任意代码。在检查或渲染未经您批准的文件之前，Shrimply 会发出提示。您可以选择**取消**、**信任 N 个文件**或**信任 N 个文件夹**。

- **信任 N 个文件** 涵盖对这些确切路径的后续编辑。
- **信任 N 个文件夹** 涵盖这些文件夹下的所有内容，包括新建的文件。

授权记录保存在**设置 → 受信任来源**中，而非项目文件中。将文件移出受信任路径后，系统会再次触发提示。

信任范围会延伸到该文件导入或运行的任何内容——这并非沙盒环境。请仅批准由您控制或您信任其作者的文件。

[Ebi](../ebi/quickstart.md)（`.ebi`）场景在 Ebi 的受限编译器内运行，不会执行任意外部程序。
