# DataFrame 与 SQL

Ebi 允许你使用 `DataFrame` 列操作或通过 `query<T>` 嵌入 SQL 来转换带类型的记录列表。两者都会生成可直接用于[图表](../elements/charts.md)的带类型数据。

## DataFrame

```ebi-demo
type Shot = { name: String, frames: Number }
let shots: List<Shot> = [
    {name="Wide shot", frames=120},
    {name="Cutaway", frames=36},
    {name="Close-up", frames=72},
    {name="End card", frames=48}
]
let frame = DataFrame(shots)
let minimum_frames = reflect(48)
frame[frame["frames"] >= minimum_frames].sort_values("frames", ascending=false)
```

更改**最小帧数**以调整阈值。当你需要将行或某列作为带类型的 `List` 取回时，请调用 `.to_list()`。

### 行与列操作

| 操作 | 用途 |
| --- | --- |
| `df["value"]` | 提取带类型的列（`Series`）。 |
| `df.select(["x", "y"])` | 保留指定的列。 |
| `df[df["value"] > 0]` | 使用基于 `df` 构建的布尔掩码过滤行。 |
| `df.assign(ratio=df["x"] / df["y"])` | 添加或替换列。 |
| `df.sort_values("value", ascending=false)` | 对行进行排序。 |
| `df.head(5)`, `df.tail(5)` | 取前几行或后几行。 |
| `df.groupby("category").agg({value="sum"})` | 按分组聚合行。 |
| `df.merge(other, on="id", how="left")` | 按键列连接数据帧。 |
| `df["value"].mean()`, `.sum()`, `.count()`, `.min()`, `.max()` | 汇总统计某列。 |
| `df["value"].isna()`, `.fillna(0)` | 检测或替换缺失值。 |
| `df.dropna(subset=["value"])` | 删除所选列中存在缺失值的行。 |

每次操作都会返回一个新的不可变 `DataFrame`。列名必须为字面量，且布尔掩码必须来自正在过滤的同一数据帧。

## SQL 查询

使用 `query<T>` 对一个或多个带类型的记录列表运行 SQL，并取回经过类型检查的 `List<T>`：

```ebi-demo
type Caption = { speaker: String, words: Number }
let captions: List<Caption> = [
    {speaker="Narrator", words=8},
    {speaker="Guest", words=15},
    {speaker="Host", words=23}
]
let minimum_words = reflect(10)
query<Caption>(
    "SELECT speaker, words FROM captions WHERE words >= {minimum_words} ORDER BY words",
    tables={captions=captions},
)
```

更改**最小词数**以过滤结果行。在 SQL 字符串中使用 `{value}` 安全地绑定参数，或使用 `SqlIdent(name)` 引用动态标识符。`query<Caption>` 会验证返回的列是否与 `Caption` 匹配。对于可空列请使用 `Option<T>`，并在行顺序重要时使用 `ORDER BY`。
