# Blender

在桌面端，Shrimply 使用本地安装的 Blender 直接在时间轴上检查和渲染 `.blend` 文件。Blender 来源在检查或渲染前需要获得批准；请参阅[来源信任](../integrations.md#source-trust)。

## 配置

在 macOS 上，Shrimply 默认检查 `/Applications/Blender.app/Contents/MacOS/Blender`。如需选择其他安装路径（或在 Linux 和 Windows 上配置 Blender），请打开 **设置 → 集成**，点击 Blender 下的 **选择…**，然后选择 Blender 可执行文件。所选的 Blender 版本必须支持你的 `.blend` 文件（包括压缩的 `.blend` 文件）。

## 在时间轴上使用场景

将 `.blend` 文件拖放到视频轨道上，或选择 **添加 → 导入媒体…**。选中片段即可在检查器中选择其场景、视图层、摄像机和预览设置。
