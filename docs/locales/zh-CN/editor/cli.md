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

两个命令都会返回一个 `target`，你可以将其传给 `--project` 或通过 `SHRIMPLY_PROJECT` 设置（本地 `.shrimp` 路径或 `SERVER_URL#PROJECT_UUID`）。将 `SHRIMPLY_CLIP` 设为 `clips list` 输出的片段 UUID，即可避免重复指定片段目标。显式传入的标志会覆盖环境变量默认值。

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

## 渲染项目

无需打开编辑器即可渲染 `.shrimp` 项目（若存在活动会话，渲染将使用其当前快照）：

```console
$ shrimply render --project project.shrimp -o video.mp4
$ shrimply render --help
```

请先在编辑器中导入[外部时间轴](interchange.md)并保存为 `.shrimp` 文件。Blender 和 Manim 源必须已在**设置 → 受信任源**中获得批准。

## 播放性能基准测试

- `shrimply player performance --project project.shrimp` 从已打开的编辑器会话读取滚动平均值/P95/P99 耗时（单位为纳秒）。
- `shrimply player benchmark --project project.shrimp --frames 120` 在原生预览工作进程上执行无头冷启动和热启动测试，并报告吞吐量、延迟及逐阶段性能分析数据。
