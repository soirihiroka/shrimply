# DaVinci Resolve

Shrimply 支持导入原生 DaVinci Resolve 项目（`.drp`，从项目管理器导出）和时间轴（`.drt`，从选定时间轴导出）。如需获得更完整的特效、标记和变速保真度，或将编辑导出回 DaVinci Resolve，请使用 [OpenTimelineIO](otio.md)（`.otio`）、[Final Cut Pro XML](final-cut-pro.md)（`.fcpxml`）、[Final Cut Pro 7 XML](premiere.md)（`.xml`）或 [CMX 3600 EDL](edl.md)（`.edl`）。有关媒体路径及 MKV/WebM 处理方式，请参阅[时间轴交换](../interchange.md#media-handling)。

## 导入（`.drp` / `.drt`）

下方仅转换标记为**支持**和**近似支持**的行；其余内容均会省略。

| DaVinci Resolve 功能 | 状态 | 转换结果 |
| --- | --- | --- |
| 时间轴选择 | 近似支持 | 若识别到活动时间轴则使用该时间轴，否则使用第一个时间轴。如需导入其他时间轴，请分别导出为单独的 `.drt` 文件。 |
| 项目名称、帧率和画布尺寸 | 支持 | 取自时间轴（项目名称未设置时回退为 Resolve 项目名称）。 |
| 视频和音频轨道 | 支持 | 按顺序导入。 |
| 轨道标志（可见性、静音、锁定、路由） | 不导入 | 省略。 |
| 片段、剪辑点位置、间隙、修剪和片段启用状态 | 支持 | 保留相对于时间轴起点的位置、源修剪、流索引、媒体帧率以及片段启用状态。 |
| 重叠片段 | 近似支持 | 移至相邻轨道。 |
| 基于文件的媒体引用 | 支持 | 解析本地路径，离线文件保留其路径以便重新链接。没有基于文件源的片段将被跳过。 |
| 复合片段和嵌套时间轴 | 近似支持 | 转换为折叠序列。帧率或画布尺寸不同的嵌套时间轴会调整以适配外层项目；适配后长度不足一输出帧的片段将被跳过。 |
| 转场（`Sm2TiTransition`） | 近似支持 | 相邻片段之间的视频和音频转场会转换为匹配的 Shrimply 剪辑点转场；边缘转场会转换为入场或出场淡变。 |
| 字幕（`SubtitleTrackVec`） | 近似支持 | 纯文本字幕项会以默认样式导入为 Shrimply 字幕；无法读取的字幕项将被跳过。 |
| 变速与时间重映射 | 不导入 | 省略；片段以正常速度播放。如需传输速度更改，请从 Resolve 导出 `.otio` 或 `.fcpxml`。 |
| 特效、Fusion 标题与合成以及调色 | 不导入 | 省略。 |
| 片段标记 | 不导入 | 省略。如需传输标记，请从 Resolve 导出 `.otio`、`.fcpxml` 或 `.xml`。 |
| Fairlight 音频特效和路由 | 不导入 | 省略。 |

## 导出到 DaVinci Resolve

Shrimply 不生成原生 `.drp` 或 `.drt` 数据库。要将 Shrimply 时间轴发送到 DaVinci Resolve，请在**导出 → 文件类型**下导出 Resolve 支持的任意一种交换格式：

- **[Final Cut Pro XML](final-cut-pro.md)**（`.fcpxml`）— 对关键帧、变换、裁剪、混合模式、变速、标题、字幕和常见效果具有最佳整体保真度。
- **[Final Cut Pro 7 XML](premiere.md)**（`.xml`）— 适用于包含链接音视频编组和关键帧的整数或 NTSC 帧率时间轴的理想替代方案。
- **[OpenTimelineIO](otio.md)**（`.otio`）— 清晰的剪辑结构、折叠序列、恒定速度和标记。
- **[CMX 3600 EDL](edl.md)**（`.edl`）— 适用于传统套底（conform）工作流的单轨道切点、叠化和标记。
