# DataFrame 與 SQL

Ebi 讓您可以使用 `DataFrame` 欄位操作或透過 `query<T>` 內嵌 SQL，來轉換具型別的記錄列表。兩者都能產生可用於[圖表](../elements/charts.md)的具型別資料。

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

變更 **最小影格數（Minimum Frames）** 以調整門檻。當您需要將各列或單一欄位以具型別的 `List` 傳回時，請呼叫 `.to_list()`。

### 列與欄操作

| 操作 | 用途 |
| --- | --- |
| `df["value"]` | 擷取具型別的欄位（`Series`）。 |
| `df.select(["x", "y"])` | 保留指定的欄位。 |
| `df[df["value"] > 0]` | 使用由 `df` 建構的布林遮罩篩選資料列。 |
| `df.assign(ratio=df["x"] / df["y"])` | 新增或取代欄位。 |
| `df.sort_values("value", ascending=false)` | 排序資料列。 |
| `df.head(5)`, `df.tail(5)` | 取得最前或最後幾列。 |
| `df.groupby("category").agg({value="sum"})` | 依分組彙總資料列。 |
| `df.merge(other, on="id", how="left")` | 依鍵欄位聯結資料表。 |
| `df["value"].mean()`, `.sum()`, `.count()`, `.min()`, `.max()` | 摘要統計欄位。 |
| `df["value"].isna()`, `.fillna(0)` | 偵測或取代遺漏值。 |
| `df.dropna(subset=["value"])` | 捨棄指定欄位中帶有遺漏值的資料列。 |

每個操作都會傳回一個新的不可變 `DataFrame`。欄位名稱必須是常值（literal），且布林遮罩必須來自正在被篩選的資料表。

## SQL 查詢

使用 `query<T>` 對一個或多個具型別的記錄列表執行 SQL，並取回經過檢查的 `List<T>`：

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

變更 **最小字數（Minimum Words）** 以篩選結果資料列。在 SQL 字串中使用 `{value}` 來安全地繫結參數，或使用 `SqlIdent(name)` 來為動態識別字加上引號。`query<Caption>` 會驗證傳回的欄位是否與 `Caption` 相符。對於可為空值的欄位請使用 `Option<T>`，而只要資料列順序重要，就請加上 `ORDER BY`。
