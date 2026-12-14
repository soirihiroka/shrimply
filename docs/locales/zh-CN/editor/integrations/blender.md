# Blender

在桌面端，Shrimply 使用本地安装的 Blender 来读取和渲染 `.blend` 文件。在 macOS 上，默认可执行文件为 `/Applications/Blender.app/Contents/MacOS/Blender`。如需使用其他安装路径，或在其它平台上配置 Blender，请打开应用菜单并选择 设置 → 集成。在 **Blender** 下点击 **选择…** 并选择 Blender 可执行文件。Shrimply 会检查所选可执行文件，并为后续项目记住该设置。

Blender 会直接读取文件元数据，包括压缩的 `.blend` 文件。所配置的 Blender 安装版本必须支持该文件的版本。如果 Blender 无法打开该文件，导入时会报错。

选择 Blender 后，可通过 添加 → 导入媒体… 将 `.blend` 文件导入到视频轨道，或直接将其拖放到时间轴上。选中该片段即可在检查器中选择其场景、视图层、摄像机和预览设置。

Blender 来源在检查元数据或渲染之前需要获得批准。有关文件和文件夹信任设置，请参阅[来源信任](../integrations.md#source-trust)。
