# Blender

在桌面端，Shrimply 使用本地安装的 Blender 直接在时间轴上检查和渲染 `.blend` 文件。Blender 来源在检查或渲染前需要获得批准；请参阅[来源信任](../integrations.md#source-trust)。

Blender 场景仅适用于本地桌面项目，不兼容共享的 [Project Server](../../servers/project-server.md) 项目或[网页版编辑器](../web.md)。由于 Blender 在本地运行，且 `.blend` 文件可能依赖项目服务器之外的外部纹理、链接库和其他文件，请先将 Blender 场景渲染为媒体文件，再添加到共享项目中。

## 配置

在 macOS 上，Shrimply 默认检查 `/Applications/Blender.app/Contents/MacOS/Blender`。如需选择其他安装路径（或在 Linux 和 Windows 上配置 Blender），请打开 **设置 → 集成**，点击 Blender 下的 **选择…**，然后选择 Blender 可执行文件。所选的 Blender 版本必须支持你的 `.blend` 文件（包括压缩的 `.blend` 文件）。

## 在时间轴上使用场景

将 `.blend` 文件拖放到视频轨道上，或选择 **添加 → 导入媒体…**。选中片段即可在检查器中选择其场景、视图层、摄像机和预览设置。
