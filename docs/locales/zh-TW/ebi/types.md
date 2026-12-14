# 資料型別

內建型別包含 `Number`、`Bool`、`String`、`Color`、數值單位、`Fraction`、`Element`、`Font`、`Random`、`Option<T>`、`List<T, N>`、`Array<T>`、`Dict`、`Data`、`DataFrame`、`Curve`、`Texture`、紀錄（record）、列舉（enum）與字面值聯集（literal union）。

複合型別與領域專用型別的詳細 API：

- [集合](types/collections.md) — `List<T, N>`、切片、`Array<T>`、`Dict`、`Counter`、`ChainMap` 與 `OrderedDict`
- [DataFrame 與 SQL](types/dataframes-and-sql.md) — `DataFrame`、`Series` 與強型別 `query<T>` SQL 查詢
- [顏色](types/colors.md) — 色彩空間、混色、感知調整與轉換
- [曲線](types/curves.md) — 關鍵影格曲線與幾何路徑
- [紋理](types/textures.md) — `Texture` 建立、濾鏡、遮罩與合成

## 數字、單位與精確數學運算

- **精確算術：**數字與時間皆採用受檢有理數運算，因此時間軸永遠不會累積浮點數誤差。`Fraction(num, den)` 提供 `.numerator` 與 `.denominator` 屬性。
- **持續時間：**`0.5s`、`250ms`、`7m`、`4m1s`、`1s250ms`（複合單位依 `m`、`s`、`ms` 遞減順序排列）。
- **版面與角度：**`pt`、`px`（`96px == 72pt`）、`%`、`deg`。不相符的單位會明確回報錯誤。
- **向量與矩陣：**數值 `List` 支援逐元素算術、`dot`、`norm`、`cross` 與 `concat(a, b)`。以列為主（row-major）的巢狀清單（`List<List<Number, 3>, 2>`）支援矩陣 `*`、`transpose` 與 `inverse`（最高支援 64×64）。

### 純量轉型與轉換

函式呼叫會先嘗試精確的型別比對，若不符合則允許每個引數進行一次支援的純量轉型（例如，將 `"1.5"` 傳遞給 `Number` 參數）。無效的字串會因轉換錯誤而失敗。

- 當 `Duration` 傳遞給 `Number` 參數、從 `Number` 運算式回傳，或在算術／比較運算（例如 `2 + 500ms` 或 `500ms < 1`）中混用時，會轉換為精確秒數。將持續時間乘以數字會回傳 `Duration`；兩個持續時間相除則會回傳無單位的比值。
- 傳遞給 `Duration` 參數的 `Number` 會解讀為秒數（`wait(0.5)` 會等待 `500ms`）。
- 將 `Number` 或 `Duration` 傳遞給 `String` 參數時，會以類似 `str(value)` 的方式格式化（預設的持續時間格式會使用秒與毫秒，例如 `"1s500ms"`，或精確分數如 `"1/3s"`）。當兩個多載分支需要相同次數的轉型時，Ebi 會優先選擇字串轉換較少的那一個。

明確建構函式與剖析函式：

- `float(value)` — 剖析小數或持續時間字串，並將持續時間轉換為秒數。
- `int(value)` — 剖析整數或持續時間字串，將數字向零無條件捨去為整數，並將布林值轉換為 `0` 或 `1`。
- `bool(value)` — 轉換零／非零數字以及 `"false"`／`"true"` 字串。
- `Duration(value)` — 轉換秒數或剖析帶有單位的字串，例如 `"1s500ms"`。
- `try_int`、`try_float`、`try_bool`、`try_duration` — 當剖析可能失敗時回傳 `Option<T>`。
- `str(value, format=...)` — 將任何值格式化為文字。

## 字串與格式化

一般字串無須加上 `f` 前綴即可內插運算式並使用 Python 風格的格式規格。原始字串 `r"..."` 會將大括號保留為字面字元，同時仍保留標準跳脫字元（`\n`、`\"`）。雙重大括號用來寫出字面大括號。三重引號（`"""..."""` / `'''...'''`）會保留多行文字。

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

`str(value, format="08b")` 使用相同的格式器（支援 `b`、`o`、`x`、`X`、`d`、`c`、`f`、`F`、`e`、`E`、`g`、`G`、`%`、`conversion="s"|"r"|"a"`、對齊、填補字元、正負號與精確度；不支援地區設定 `n`）。

字串方法會以 Unicode 純量值為單位運作：`len()`（或 `len(text)`）、`trim()`、`split(separator)`（非空分隔符，會保留空片段）、`replace(from, to)`，以及 `pad_start` / `pad_end` / `pad_center(width, fill?)`（單一字元填補，預設為空白字元）。

## 紀錄、列舉、Option 與聯集

紀錄型別（record type）屬於結構型別，並可使用 `&` 與 `-` 進行組合：

```ebi
type RunInfo = { run: String, n: Number }
type Measurements = { x: Number, y: Number }
type Sample = RunInfo & Measurements
type Coordinates = Sample - RunInfo
```

- **列舉（Enum）**支援承載資料與窮舉式 [`match`](syntax.md#match-statements)。
- **`Option<T>`** 表示選用值（`Some` / `None`）。使用 `option.unwrap(default)` 來取出值或在為空時改用預設值。
- **字串字面值聯集**定義了封閉的選項集合，並可使用 `type` 命名：

```ebi-demo
type Variant = "before" | "after"
fn select_variant(variant: Variant): Variant { return variant }
select_variant("before")
```

標準函式庫提供 `Easing` 與 `EditAnimation`，你也可以定義範圍更窄的別名，例如 `type AnimationType = "type" | "morph"`。

## 隨機值

`Random(seed=42)` 會建立一個具確定性的隨機來源（種子預設為 `0`）。種子與取樣索引皆為非負 64 位元整數。每個方法都會接收一個明確的取樣索引，因此無論以何種順序取樣，都會得到完全相同的結果：

```ebi-demo
let rng = Random(seed = 42)
let x = rng.number(0, min = -40%, max = 40%)
let count = rng.integer(1, min = 1, max = 5)
let visible = rng.chance(2, probability = 0.75)
let direction = rng.choose(3, [-1, 1])
{x=x, count=count, visible=visible, direction=direction}
```

`number` 與 `integer` 包含 `min` 且排除 `max`。未指定界線時，`number` 會在 `[0, 1)` 區間取樣；傳入相符的單位界線即可直接對百分比、持續時間或角度進行取樣。`integer` 需要同時指定上下界，`chance` 接收 `[0, 1]` 區間的機率，而 `choose` 則會從非空清單或陣列中挑選一個項目。
