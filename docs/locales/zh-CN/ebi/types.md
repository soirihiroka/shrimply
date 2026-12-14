# 数据类型

内置类型包括 `Number`、`Bool`、`String`、`Color`、数值单位、`Fraction`、
`Element`、`Font`、`Random`、`Option<T>`、`List<T, N>`、`Array<T>`、`Dict`、
`Data`、`DataFrame`、`Curve`、`Texture`、记录、枚举和字面量联合类型。

复合类型与领域类型的详细 API：

- [集合](types/collections.md) — `List<T, N>`、切片、`Array<T>`、`Dict`、`Counter`、`ChainMap` 与 `OrderedDict`
- [DataFrame 与 SQL](types/dataframes-and-sql.md) — `DataFrame`、`Series` 与带类型的 `query<T>` SQL 查询
- [颜色](types/colors.md) — 色彩空间、混合、感知调整与转换
- [曲线](types/curves.md) — 关键帧曲线与几何路径
- [纹理](types/textures.md) — `Texture` 创建、滤镜、遮罩与合成

## 数值、单位与精确数学

- **精确算术：** 数值和时间使用受检有理数算术，从而使时间轴永远不会累积
  浮点漂移。`Fraction(num, den)` 公开 `.numerator` 和 `.denominator`。
- **时长：** `0.5s`、`250ms`、`7m`、`4m1s`、`1s250ms`（按 `m`、`s`、`ms` 递减
  顺序排列的复合单位）。
- **布局与角度：** `pt`、`px`（`96px == 72pt`）、`%`、`deg`。单位不匹配会显式
  报错失败。
- **向量与矩阵：** 数值 `List` 支持逐元素算术、`dot`、`norm`、`cross` 和
  `concat(a, b)`。按行优先嵌套的列表（`List<List<Number, 3>, 2>`）支持矩阵
  `*`、`transpose` 和 `inverse`（最大 64×64）。

### 标量强制转换与转换

函数调用会先尝试精确类型匹配，然后允许每个参数进行一次受支持的标量强制转换
（例如，将 `"1.5"` 传给 `Number` 参数）。无效字符串会因转换错误而失败。

- `Duration` 在传给 `Number` 参数、从 `Number` 表达式返回，或参与诸如
  `2 + 500ms` 或 `500ms < 1` 的算术/比较运算时，会转换为精确秒数。将时长乘以
  数值会返回 `Duration`；两个时长相除会返回无单位比率。
- 传给 `Duration` 参数的 `Number` 会被解释为秒（`wait(0.5)` 会等待 `500ms`）。
- 将 `Number` 或 `Duration` 传给 `String` 参数会像 `str(value)` 一样对其进行
  格式化（默认时长格式使用秒和毫秒，例如 `"1s500ms"`，或精确分数，例如
  `"1/3s"`）。当两个子句需要相同次数的强制转换时，Ebi 会优先选择字符串转换
  次数更少的那个。

显式构造函数与解析器：

- `float(value)` — 解析小数或时长字符串，并将时长转换为秒。
- `int(value)` — 解析整数或时长字符串，将数值向零截断，并将布尔值转换为
  `0` 或 `1`。
- `bool(value)` — 转换零/非零数值以及 `"false"`/`"true"` 字符串。
- `Duration(value)` — 转换秒数或解析带有单位的字符串，例如 `"1s500ms"`。
- `try_int`、`try_float`、`try_bool`、`try_duration` — 在解析可能失败时返回
  `Option<T>`。
- `str(value, format=...)` — 将任意值格式化为文本。

## 字符串与格式化

普通字符串无需 `f` 前缀即可插值表达式并使用 Python 风格的格式规范。原始字符串
`r"..."` 会保留花括号的字面意义，同时保留标准转义（`\n`、`\"`）。双花括号表示
字面花括号。三引号（`"""..."""` / `'''...'''`）会保留多行文本。

```ebi-demo
let num = 42
let binary = "bits={num:08b}"
let fraction = "share={0.125:.1%}"
let literal = r"{this is literal text}"
mut count = 1
sig caption = "count={count}"
count = 2
{binary=binary, fraction=fraction, literal=literal, caption=caption}
```

`str(value, format="08b")` 使用相同的格式化器（`b`、`o`、`x`、`X`、`d`、`c`、
`f`、`F`、`e`、`E`、`g`、`G`、`%`、`conversion="s"|"r"|"a"`、对齐、填充、符号和
精度；拒绝区域设置格式 `n`）。

字符串方法基于 Unicode 标量值运行：`len()`（或 `len(text)`）、`trim()`、
`split(separator)`（非空分隔符，保留空片段）、`replace(from, to)`，以及
`pad_start` / `pad_end` / `pad_center(width, fill?)`（单字符填充，默认为空格）。

## 记录、枚举、Option 与联合类型

记录类型是结构化的，可通过 `&` 和 `-` 进行组合：

```ebi
type RunInfo = { run: String, n: Number }
type Measurements = { x: Number, y: Number }
type Sample = RunInfo & Measurements
type Coordinates = Sample - RunInfo
```

- **枚举**支持载荷和穷尽式 [`match`](syntax.md#match-statements)。
- **`Option<T>`** 表示可选值（`Some` / `None`）。使用 `option.unwrap(default)`
  提取值或回退到默认值。
- **字符串字面量联合类型**定义封闭的选项集合，并可使用 `type` 命名：

```ebi-demo
type Variant = "before" | "after"
fn select_variant(variant: Variant): Variant { return variant }
select_variant("before")
```

标准库提供了 `Easing` 和 `EditAnimation`，你也可以定义更窄的别名，例如
`type AnimationType = "type" | "morph"`。

## 随机值

`Random(seed=42)` 创建一个确定性随机源（种子默认为 `0`）。种子和采样索引均
为非负 64 位整数。每个方法都接受显式采样索引，因此按任意顺序采样都会得到相同
的结果：

```ebi-demo
let rng = Random(seed = 42)
let x = rng.number(0, min = -40%, max = 40%)
let count = rng.integer(1, min = 1, max = 5)
let visible = rng.chance(2, probability = 0.75)
let direction = rng.choose(3, [-1, 1])
{x=x, count=count, visible=visible, direction=direction}
```

`number` 和 `integer` 包含 `min` 且不包含 `max`。不带边界时，`number` 在
`[0, 1)` 内采样；传入单位匹配的边界即可直接对百分比、时长或角度采样。
`integer` 需要同时指定两个边界，`chance` 接受 `[0, 1]` 内的概率，而
`choose` 从非空列表或数组中选取一项。
