# CLI

[桌面端 CLI 安装程序](../editor/cli.md)会同时添加 `ebi` 和 `shrimply`。你可以直接通过 `ebi` 运行 Ebi 工具，或通过 `shrimply ebi` 运行。独立的 `ebi` 二进制文件也支持这些工具。

```console
$ shrimply ebi check scene.ebi
$ shrimply ebi watch scene.ebi --output preview.png
$ shrimply ebi render scene.ebi --time 500ms --output frame.png
$ shrimply ebi render deck.ebi --page 2 --output slide-02.png
$ shrimply ebi pages deck.ebi --output slides/
$ shrimply ebi video scene.ebi --output animation.mp4
```

## 脚本与交互式会话

`ebi run FILE` 会输出最后一个表达式或显式 `return` 语句的值。没有返回结果的入口会输出 `()`。使用 `ebi run -` 从标准输入读取，或使用 `--json` 获取结构化结果。

```console
$ printf 'let price = 12\nprice * 3\n' | ebi run -
36
$ ebi repl
```

在 Ebi 提示符下，输入表达式或定义函数。

```ebi-repl
> let price = 12
> fn triple(value: Number): Number {
...     return value * 3
... }
> triple(price)
36
```

在 REPL 中，按 Tab 键可自动补全 Ebi 名称、成员和具名参数。使用方向键编辑当前行或调出历史记录。未闭合的代码块和调用会在 `...` 提示符处继续输入。Ctrl-C 清除当前输入，`.reset` 清除当前会话中的定义，Ctrl-D 或 `.exit` 关闭会话。对于标准输入和 REPL，导入和资源从当前目录解析；对于 `ebi run FILE`，则从脚本所在目录解析。这两个子命令在 `shrimply ebi` 下同样适用。

## 子命令

* `lint`：对入口文件及其导入项进行解析和类型检查，在不加载数据资源或构建帧的情况下报告静态性能警告。
* `check`：完整求值、验证视觉契约，并强制执行原生几何检查。
* `fmt FILE`：在不求值的情况下输出规范格式化后的源码。使用 `--check` 在需要修改时以退出码 1 退出，使用 `--write` 原子性地原地更新文件，或使用 `-` 从标准输入读取。排版标志：`--indent-width 2`、`--line-width 80`、`--tabs`。将 `lint`/`check --check-format` 与 `--deny-warnings` 结合使用可强制执行格式检查（错误码 `F101`）。
* `duration`：在不渲染的情况下计算精确的时间轴时长。对于显式无限期动画，会报告 `forever`（及其有限前缀时长）。
* `inspect`：将源码依赖、反射输入、已解析的类型与符号、时间布局、验证依据和诊断信息导出为 JSON。
* `render` / `pages` / `video` / `watch`：渲染单帧（`--time`、`--frame` 或从 1 开始的 `--page`）、将所有演示页面渲染到输出目录（`pages --output DIR`）、导出 H.264 MP4 视频，或监听文件系统变更并自动重新渲染。对于无固定时长的场景，视频导出需要指定有限的 `--duration`。
* `profile`：测量准备阶段以及冷/热帧通道的耗时，不进行光栅化或 PNG 编码。

通过 `ebi video` 或 `shrimply ebi video`，桌面安装版本会将 GPU 帧发送至平台的 H.264 编码器。单独构建的独立可执行文件支持 `--ffmpeg PATH`，并将 RGBA 流式传输至所选的 FFmpeg 可执行文件。

## 反射输入覆盖

使用 `--set` 向 `reflect(...)` 输入传入带类型的 JSON 值。将此示例保存为 `scene.ebi`。

```ebi
let seconds = reflect(2)
wait(seconds * 1s)
```

```console
$ shrimply ebi check scene.ebi --set scene.ebi::seconds=4
```

## 默认值、标志与退出码

* 默认值：`1920×1080`、`30` FPS 和 `96` DPI（可通过 `--width`、`--height`、`--fps`、`--dpi` 覆盖）。
* `--progress` 会在 stderr 上输出分阶段的 JSON 进度信息，而不影响 stdout。
* `--warn-operations N` 和 `--warn-prepare-ms N` 用于调整警告阈值（而非执行上限）。
* 退出状态码：`0` 表示成功，`1` 表示验证/求值错误或被 `--deny-warnings` 拒绝的警告，`2` 表示无效参数。
