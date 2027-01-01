# OpenTimelineIO

Shrimply 支持导入和导出普通的 `.otio` 时间轴（`Timeline.1` / `Stack.1`）。导入时，请在导入对话框中选择画布尺寸和帧率（请匹配原序列设置以获得最接近的时间对齐）。有关媒体路径及 MKV/WebM 处理方式，请参阅[时间轴交换](../interchange.md#media-handling)。

仅传输标记为**支持**和**近似支持**的行；其余内容均会被省略。

| OTIO 功能 | 导入 | 导出 | 说明 |
| --- | --- | --- | --- |
| 项目名称 | 支持 | 支持 | 作为时间轴名称存储（导入时若未设置则回退为 `.otio` 文件名）。 |
| 画布尺寸和帧率 | 不导入 | 近似支持 | 核心 OTIO 不存储画布尺寸；导出会将项目帧率写入 `RationalTime.1` 值中，导入时可自行选择画布尺寸和帧率。 |
| 视频和音频轨道 | 支持 | 支持 | 轨道顺序、启用状态和 Shrimply 轨道增益元数据支持双向传输。 |
| 片段、已禁用的片段和间隙（`Clip.1`、`Clip.2`、`Gap.1`、`Filler.1`） | 支持 | 支持 | 切点、修剪、禁用状态和间隙均可完整传输。导入时会对齐到输出帧网格并跳过短于一帧的片段。 |
| 源修剪和媒体时间码 | 支持 | 支持 | 使用 `source_range` 和 `available_range`。 |
| 本地媒体（`ExternalReference.1`） | 支持 | 支持 | 支持绝对路径、相对路径和 `file:` URL。脱机的本地文件在导入时会保留路径以便重新链接。 |
| 嵌套堆栈和轨道 | 近似支持 | 近似支持 | 折叠序列会作为应用了修剪的嵌套 `Stack.1` 节点传输。 |
| 转场（`Transition.1`） | 近似支持 | 近似支持 | 叠化（`SMPTE_Dissolve`）、命名转场（`Custom_Transition`）和边缘淡变可在相邻片段之间或片段边缘传输。 |
| 恒定速度、倒放和定格（`LinearTimeWarp.1`、`FreezeFrame.1`） | 近似支持 | 支持 | 恒定速度、倒放和定格帧通过标准 OTIO 时间效果传输。 |
| 生成器（`GeneratorReference.1`） | 近似支持 | 近似支持 | 纯色（`kdenlive:SolidColor`）、SMPTE 彩条（`SMPTEBars`）、白噪声（`WhiteNoise`）和 Shrimply 文本（`shrimply:Text`）支持双向传输。 |
| 片段和时间轴标记（`Marker.2`） | 近似支持 | 近似支持 | 片段标记会附加到片段上；时间轴评论会作为带有颜色名称的堆栈级标记传输。 |
| Shrimply 片段元数据 | 近似支持 | 近似支持 | 静态不透明度、混合模式、增益、声像和流索引通过 `metadata.shrimply` 完整往返保留。 |
| 变换、裁剪、关键帧、视频/音频效果和字幕 | 不导入 | 不导出 | 省略；如需效果和关键帧，请使用 [Final Cut Pro XML](final-cut-pro.md)、[Kdenlive](kdenlive.md) 或 [FCP7 XML](premiere.md)。 |
| OTIO 捆绑包（`.otioz`、`.otiod`） | 不导入 | 不导出 | 仅支持带有独立本地媒体的普通 `.otio` 文件。 |
