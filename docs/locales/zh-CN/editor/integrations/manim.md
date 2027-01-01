# Manim

Shrimply 可以将 [3b1b Manim](https://github.com/3b1b/manim) 场景放到时间轴上。该场景会按项目的画布尺寸和帧率进行渲染，并带有透明背景。

Manim 文件在运行前需要获得批准。请参阅[来源信任](../integrations.md#source-trust)。

Manim 场景仅适用于本地桌面项目，不兼容共享的 [Project Server](../../servers/project-server.md) 项目或[网页版编辑器](../web.md)。由于 Manim 直接针对本地文件执行 Python 代码，且可能导入同级模块或外部资产，请先将 Manim 场景渲染为媒体文件，再添加到共享项目中。

## 创建场景

Shrimply 使用固定版本的 ManimGL。在 Windows 和 Flatpak 上，首次打开 Manim 场景时，Shrimply 会下载 Manim 环境并将其缓存以供离线使用。Windows 在可用时会使用 `UV` 环境变量或 `PATH` 中的 `uv`。否则，Shrimply 会下载并校验 `uv.exe`，并将其保存在 `%LOCALAPPDATA%\Shrimply\uv` 中。

场景文件会导入 `manimlib` 并定义至少一个 `Scene` 子类。

```python
from manimlib import *


class HelloShrimply(Scene):
    def construct(self):
        square = Square()
        circle = Circle()
        circle.set_fill(BLUE, opacity=0.5)

        self.play(ShowCreation(square))
        self.wait()
        self.play(ReplacementTransform(square, circle))
        self.wait()
```

场景中的 `play` 和 `wait` 调用决定了其时长。场景加载后，Shrimply 会将时间轴条目更新为该时长。没有 `play` 或 `wait` 调用的场景将成为单帧静止画面。

## 导入和编辑场景

使用 **导入媒体…** 将 `.py` 文件导入到视频轨道，或将其拖放到时间轴上。选中该条目即可在检查器中打开其 Manim 控件。

如果文件中定义了多个场景类，请使用 **场景** 控件选择其中一个。更改场景会清除先前所选场景的参数值。**抗锯齿** 可以平滑边缘，但耗时更长。

编辑 Python 源码后，点击 Manim 检查器中的重新加载按钮即可重新构建场景，并刷新其场景列表和参数。Python 错误也会显示在同一检查器中。

## 在检查器中公开参数

`shrimply_manim` 可将 Python 值转换为检查器控件。每次调用都会返回在 Shrimply 中设置的值；如果尚未设置，则返回默认值。Shrimply 在加载场景时提供 `shrimply_manim`，它并非上游 Manim 的组成部分。

请在 `construct` 内部调用这些函数，以便每个场景仅公开自己的控件：

```python
from fractions import Fraction

from manimlib import *
from shrimply_manim import use_color, use_fraction, use_float, use_option


class ReflectedScene(Scene):
    def construct(self):
        radius = use_float(
            1.0,
            min=0.25,
            max=3.0,
            step=0.25,
            key="radius",
            label="Radius",
        )
        color = use_color("blue3", key="color", label="Color")
        entrance = use_option(
            ["Draw", "Fade"],
            key="entrance",
            label="Entrance",
        )
        hold = use_fraction(
            Fraction(1, 2),
            key="hold",
            label="Hold time",
        )

        circle = Circle(radius=radius)
        circle.set_fill(color, opacity=0.5)
        if entrance == "Draw":
            self.play(ShowCreation(circle))
        else:
            self.play(FadeIn(circle))
        self.wait(hold)
```

### 可用控件

| 函数 | 检查器控件 | 常用选项 |
| --- | --- | --- |
| `use_int(default=0)` | 整数字段 | `min`、`max` 和正数 `step` |
| `use_float(default=0.0)` | 小数字段 | `min`、`max` 和正数 `step` |
| `use_fraction(default=Fraction(0))` | 精确小数字段 | 用于时长及其他需要保持精确的值 |
| `use_color(default="blue3")` | 颜色选择器 | `#RRGGBB` 值，或 `blue1` 到 `blue5` 的 Adwaita 颜色，以及同理的 green、yellow、orange、red、purple、brown、light 和 dark |
| `use_option(options, default=None)` | 选择菜单 | 非空且元素唯一的字符串序列；省略 `default` 时默认使用第一项 |
| `use_bool(default=False)` | 开关 | `True` 或 `False` |
| `use_string(default="")` | 单行文本字段 | 任意字符串 |

每个函数还接受仅限关键字的 `key` 和 `label` 参数。`label` 是在检查器中显示的名称。`key` 是用于在项目中保存该值的稳定标识符。

### 参数使用规范

* 为每个参数指定明确且唯一的 `key`。自动生成的键名会遵循调用顺序，因此添加或移动参数可能会将已保存的值关联到错误的控件。
* 保持调用无条件执行且顺序稳定，这样当另一个参数发生变化时，检查器界面也能保持稳定。
* 将 `key` 的类型视为固定不变。如果类型发生改变，请选用新的 `key` 或在检查器中重置该参数。
* 模块作用域中的参数（包括场景导入的同级模块中的参数）会显示在文件中的每一个场景上。特定于某个场景的值应放在 `construct` 中。
