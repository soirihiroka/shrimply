# 集合

列表和字典是持久化的，并在快照之间共享存储：每次编辑都会返回一个新值，而现有引用会保留其先前的内容。

`value.len()` 和 `len(value)` 可互换地用于字符串、列表、数组、字典、数据对象/数组、DataFrame 以及序列。查找操作也使用接收者语法，例如 `items.get(0)` 和 `data.keys()`。

## 类型中的列表长度

`List<T, N>` 描述一个恰好包含 `N` 个元素的列表。省略 `N` 或写作 `_` 会使长度保持未指定状态：

```ebi
let values = [1, 2, 3]                 # List<Number, 3>
let triple: List<Number, 3> = values
let arbitrary: List<Number> = values
let also_arbitrary: List<Number, _> = values
type Pair<T> = List<T, 2>
```

类型检查器会在赋值、调用、返回和带类型读取中强制检查已知长度。`map`、`scan`、`sort` 和 `reverse` 会保留长度；`zip` 取较短的长度；`concat` 会将长度相加。

## 列表操作

列表方法会返回新的不可变列表，并接受命名回调、泛型回调、带守卫回调或匿名回调。例如，`[1, 2].append(3).len()` 的求值结果为 `3`。

```ebi-demo
fn square(value: Number): Number { return value * value }
fn positive(value: Number): Bool { return value > 0 }
fn combine(total: Number, value: Number): Number { return total + value }

let values = [-2, 1, 3, 3]
let squares = values.map(square)
let positives = values.filter(positive)
let total = values.fold(0, combine)
let running = values.scan(0, combine)
let distinct = values.sort().unique()
let insertion = distinct.bisect_right(3)
{squares=squares, positives=positives, total=total, running=running,
 distinct=distinct, insertion=insertion}
```

| 方法 | 行为 |
| --- | --- |
| `append(v)` / `appendleft(v)` / `pop()` / `popleft()` | 在列表任意一端执行双端队列式编辑。 |
| `get(index)` / `replace_at(index, value)` | 安全读取（`Option`）或不可变元素替换。 |
| `map(callback)` / `flat_map(callback)` | 转换每一项；`flat_map` 会将返回的列表拼接起来。 |
| `filter(callback)` | 保留谓词返回 `true` 的项。 |
| `reduce(callback)` | 从第一项开始合并（对空列表调用会失败）。 |
| `fold(initial, callback)` | 从显式初始值开始合并。 |
| `scan(initial, callback)` | 返回每一项之后的累加器值（保留长度）。 |
| `any` / `all` / `find` / `position` | 短路谓词（`find` 和 `position` 返回 `Option`）。 |
| `enumerate()` / `zip(other)` | 返回 `{index, value}` 或 `{left, right}` 记录（`zip` 在较短的列表处停止）。 |
| `take(count)` / `drop(count)` / `slice(start=..., end=..., step=...)` | 使用与切片语法相同的规则选择子列表。 |
| `reverse()` | 反转顺序，而不改变源列表。 |
| `sort(key=..., reverse=false)` | 稳定排序；可选的标量 `key` 函数对每一项仅求值一次。 |
| `unique(key=...)` | 按输入顺序保留每个标量键的首次出现。 |
| `bisect_left(value, lo=..., hi=...)` | 在升序排列输入中位于相等键之前的插入索引。 |
| `bisect_right(value, lo=..., hi=...)` | 在升序排列输入中位于相等键之后的插入索引。 |

## 切片与数组

使用 `items[start:end:step]` 对列表或 `Array<T>` 进行切片。结束边界为开区间（不包含），任意边界均可省略，负边界从末尾开始计数，负步长则向后遍历。默认步长为 `1`（步长为零会报错）。

```ebi
let items = [0, 1, 2, 3, 4]
let middle = items[1:4]      # [1, 2, 3]
let tail = items[-2:]        # [3, 4]
let every_other = items[::2] # [0, 2, 4]
let reversed = items[::-1]   # [4, 3, 2, 1]
```

连续切片会共享集合存储。对于 `Array<T>`，切片沿第一轴操作，并保留其余维度。

## Dict、Counter、ChainMap 与 OrderedDict

- **`Dict`** 使用字符串键。使用 `with_key(key, value)` 和 `without_key(key)` 对其进行编辑，使用 `get(key)` 读取可能缺失的键（`settings.get("theme").unwrap(Data("light"))`），并使用 `decode<T>` 将非结构化 `Data` 转换为带类型的值：

```ebi-demo
let settings = {"presentation": {"title": "Daily readings"}}
decode<String>(settings["presentation"]["title"])
```

- **`Counter`** 接受字符串列表、字符串（按字符计数）或带有符号计数的字典。`Counter.count` 对缺失的键返回 `0`；`Counter.update` 和 `Counter.subtract` 返回新字典；`Counter.total` 包含负计数；`Counter.elements` 会按正计数重复键；`Counter.most_common` 返回 `{key, count}` 记录（计数相同时按字典键顺序排列）：

```ebi-demo
let counts = Counter(["blue", "red", "blue", "green", "blue", "red"])
let updated = Counter.subtract(counts, ["red", "green"])
Counter.most_common(updated, 2)
```

- **`ChainMap`** 按从前到后的顺序搜索字典列表（`ChainMap.get`、`ChainMap.flatten`）。使用 `appendleft` 添加优先级更高的层。
- **`OrderedDict`** 保留按插入顺序排列的 `keys` 和 `entries`，提供 `OrderedDict.get`、`set`、`remove`，以及将键移至开头的 `move_to_end(last=false)`。
