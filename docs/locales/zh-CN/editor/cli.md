# CLI

在桌面端，前往**设置 → 集成 → 命令行**并选择**安装**，即可将 `shrimply` 和 `ebi` 添加到你的 `PATH` 中（之后需重新打开终端）。`ebi` 链接会通过同一可执行文件运行 [Ebi CLI](../ebi/cli.md)。

## 查找命令

```console
$ shrimply --help
$ shrimply cli search "trim a clip"
$ shrimply clips trim --help
$ shrimply schema clips trim
```

使用 `--project PATH` 选择项目，使用 `--dry-run` 预览受支持的编辑操作。

## 项目与活动会话

```console
$ shrimply project list --server http://localhost:27486 --query "Demo"
$ shrimply project sessions list
```

两个命令都会返回一个 `target`，可将其传递给 `--project` 或通过 `SHRIMPLY_PROJECT` 设置（本地 `.shrimplydb` 路径或 `SERVER_URL#PROJECT_UUID`）。将 `SHRIMPLY_CLIP` 设为 `clips list` 返回的片段 UUID 可避免重复指定片段目标。显式传入的参数会覆盖环境变量默认值。

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

新建桌面项目时，请选择尚未使用的数据库路径。打开现有的 `.shrimp` 快照可导入全新副本；省略 `--destination` 时将在快照旁使用未占用的文件名。

```console
$ shrimply --project demo.shrimplydb project create --name Demo
$ shrimply --project demo.shrimplydb project export --destination demo.shrimp
$ shrimply --project demo.shrimp project open --destination review.shrimplydb
$ shrimply --project review.shrimplydb project history list --grouped
$ shrimply --project review.shrimplydb project history checkout --revision 0
```

将返回的 `target` 作为下一个 `--project` 参数即可编辑该检出版本。仅指定数据库路径时会跟随默认分支。本地项目和共享项目使用相同的[历史记录命令](../servers/project-server.md#cli-version-history)。

## 渲染项目

无需打开编辑器即可渲染 `.shrimplydb` 项目（如果存在活跃会话，渲染将使用其当前快照）：

```console
$ shrimply render --project project.shrimplydb -o video.mp4
$ shrimply render --help
```

请先在编辑器中导入[外部时间轴](interchange.md)并保存为 `.shrimplydb`。Blender 和 Manim 源必须已在**设置 → 受信任的源**中批准。

## 播放性能基准测试

- `shrimply player performance --project project.shrimplydb` 从已打开的编辑器会话中读取滚动平均/P95/P99 耗时（单位为纳秒）。
- `shrimply player benchmark --project project.shrimplydb --frames 120` 仅测试预览工作线程。它会报告吞吐量、延迟和各阶段性能分析。添加 `--replays 1` 可在吞吐量测试前按项目帧率进行一次首次播放和一次重播。使用 `--preview-extent '[1280,720]'` 可设置工作线程的预览边界尺寸。
- `shrimply player benchmark --project project.shrimplydb --editor --frames 120 --replays 1` 会打开独立的编辑器窗口，将前 120 帧播放两次，随后关闭窗口并报告结果。编辑器使用其实际预览尺寸。

两种基准测试模式均读取已保存的项目。使用 `--dry-run` 可在不启动播放的情况下校验请求，使用 `--if-revision REVISION` 可要求匹配特定的内容修订版。

请保持基准测试窗口可见，且不要更改播控状态或窗口大小。编辑器模式需要本地数据库或共享项目。编辑器会按常规音频、时间轴和预览设置播放。测试结果会报告请求的预览边界像素尺寸以及每个呈现画面的纹理尺寸；无界预览渲染的 extent 为 null。

`presentations` 中的每一项对应一个计划播放的项目帧，记录相对于播放开始的请求时间、工作线程完成时间和窗口呈现时间。呈现表示编辑器已将窗口缓冲区提交给合成器，不测量物理显示器的扫描输出时间。

- `latency_ns` 测量从播放时钟上的计划帧边界到呈现的耗时，下限为实际请求耗时。
- `missed_frames` 包含延迟、跳过和未呈现的帧。`max_consecutive_misses` 给出最长连续丢帧数。
- `p95_ns` 对整轮测试进行排序统计。未呈现的帧排在所有已测延迟之后；若第 95 百分位落入未呈现帧中，则结果为 null。
- `p95_delivery_interval_ns` 测量相邻呈现画面之间的间隔。`profile` 中的耗时行仅涵盖最近采样。
