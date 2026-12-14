# 集合

列表（List）與字典（Dictionary）皆為持久性資料結構，並在快照之間共用儲存空間：每次編輯都會傳回一個新值，而現有的參考則會保留其先前的內容。

`value.len()` 與 `len(value)` 可互換用於字串、列表、陣列、字典、資料物件/陣列、DataFrame 與序列（Series）。查詢也可以使用接收者語法，例如 `items.get(0)` 與 `data.keys()`。

## 型別中的列表長度

`List<T, N>` 描述一個精確包含 `N` 個元素的列表。省略 `N` 或寫成 `_` 則表示不指定長度：

```ebi
let values = [1, 2, 3]                 # List<Number, 3>
let triple: List<Number, 3> = values
let arbitrary: List<Number> = values
let also_arbitrary: List<Number, _> = values
type Pair<T> = List<T, 2>
```

型別檢查器會在指派、呼叫、傳回與具型別讀取時強制執行已知長度。`map`、`scan`、`sort` 與 `reverse` 會保留長度；`zip` 會取較短的長度；`concat` 則會將長度相加。

## 列表操作

列表方法會傳回新的不可變列表，並接受具名、泛型、受防護（guarded）或匿名回呼函式。例如，`[1, 2].append(3).len()` 的求值結果為 `3`。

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

| 方法 | 行為 |
| --- | --- |
| `append(v)` / `appendleft(v)` / `pop()` / `popleft()` | 在列表任一端進行雙端佇列（deque）風格的編輯。 |
| `get(index)` / `replace_at(index, value)` | 安全讀取（`Option`）或不可變的元素替換。 |
| `map(callback)` / `flat_map(callback)` | 轉換每個項目；`flat_map` 會串接傳回的列表。 |
| `filter(callback)` | 保留述詞傳回 `true` 的項目。 |
| `reduce(callback)` | 從第一個項目開始合併（若為空列表則失敗）。 |
| `fold(initial, callback)` | 從明確的初始值開始合併。 |
| `scan(initial, callback)` | 傳回每個項目處理後的累加值（保留長度）。 |
| `any` / `all` / `find` / `position` | 短路求值述詞（`find` 與 `position` 傳回 `Option`）。 |
| `enumerate()` / `zip(other)` | 傳回 `{index, value}` 或 `{left, right}` 記錄（`zip` 會在較短的列表結束時停止）。 |
| `take(count)` / `drop(count)` / `slice(start=..., end=..., step=...)` | 使用與切片語法相同的規則選取子列表。 |
| `reverse()` | 在不變動來源的情況下反轉順序。 |
| `sort(key=..., reverse=false)` | 穩定排序；選用的純量 `key` 函式會對每個項目求值一次。 |
| `unique(key=...)` | 依輸入順序保留每個純量鍵首次出現的項目。 |
| `bisect_left(value, lo=..., hi=...)` | 在遞增排序的輸入中，取得相等鍵之前的插入索引。 |
| `bisect_right(value, lo=..., hi=...)` | 在遞增排序的輸入中，取得相等鍵之後的插入索引。 |

## 切片與陣列

使用 `items[start:end:step]` 對列表或 `Array<T>` 進行切片。結束索引為不含（exclusive），任何邊界皆可省略，負數邊界從尾端開始計算，負數步長則向後遍歷。預設步長為 `1`（步長為零會產生錯誤）。

```ebi
let items = [0, 1, 2, 3, 4]
let middle = items[1:4]      # [1, 2, 3]
let tail = items[-2:]        # [3, 4]
let every_other = items[::2] # [0, 2, 4]
let reversed = items[::-1]   # [4, 3, 2, 1]
```

連續的切片會共用集合儲存空間。對於 `Array<T>`，切片會沿著第一軸進行操作，並保留其餘維度。

## Dict、Counter、ChainMap 與 OrderedDict

- **`Dict`** 使用字串鍵。使用 `with_key(key, value)` 與 `without_key(key)` 進行編輯，使用 `get(key)` 讀取可能缺少的鍵（`settings.get("theme").unwrap(Data("light"))`），並使用 `decode<T>` 將非結構化的 `Data` 轉換為具型別的值：

```ebi-demo
let settings = {"presentation": {"title": "Daily readings"}}
decode<String>(settings["presentation"]["title"])
```

- **`Counter`** 接受字串列表、字串（依字元計數），或含有帶正負號計數的字典。`Counter.count` 對缺少的鍵會傳回 `0`；`Counter.update` 與 `Counter.subtract` 會傳回新的字典；`Counter.total` 包含負數計數；`Counter.elements` 會重複正數計數的鍵；`Counter.most_common` 則傳回 `{key, count}` 記錄（平手時依字典鍵的順序決定）：

```ebi-demo
let counts = Counter(["blue", "red", "blue", "green", "blue", "red"])
let updated = Counter.subtract(counts, ["red", "green"])
Counter.most_common(updated, 2)
```

- **`ChainMap`** 會由前至後搜尋字典列表（`ChainMap.get`、`ChainMap.flatten`）。使用 `appendleft` 可新增較高優先順序的層級。
- **`OrderedDict`** 會保留依插入順序排列的 `keys` 與 `entries`，並提供 `OrderedDict.get`、`set`、`remove` 以及用於將鍵移至最前面的 `move_to_end(last=false)`。
