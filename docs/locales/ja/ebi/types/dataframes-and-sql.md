# DataFrame と SQL

Ebi では、`DataFrame` の列操作または `query<T>` による埋め込み SQL を使用して、レコードの型付きリストを変換できます。どちらも[チャート](../elements/charts.md)でそのまま使用できる型付きデータを生成します。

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

カットオフを調整するには **最小フレーム数**（Minimum Frames）を変更してください。行または列を型付きの `List` として戻す必要がある場合は、`.to_list()` を呼び出します。

### 行と列の操作

| 操作 | 目的 |
| --- | --- |
| `df["value"]` | 型付き列（`Series`）を抽出します。 |
| `df.select(["x", "y"])` | 指定した列のみを保持します。 |
| `df[df["value"] > 0]` | `df` から構築したブールマスクで行をフィルタリングします。 |
| `df.assign(ratio=df["x"] / df["y"])` | 列を追加または置換します。 |
| `df.sort_values("value", ascending=false)` | 行をソートします。 |
| `df.head(5)`, `df.tail(5)` | 先頭または末尾の行を取得します。 |
| `df.groupby("category").agg({value="sum"})` | グループごとに行を集計します。 |
| `df.merge(other, on="id", how="left")` | キー列でフレームを結合します。 |
| `df["value"].mean()`, `.sum()`, `.count()`, `.min()`, `.max()` | 列を集計します。 |
| `df["value"].isna()`, `.fillna(0)` | 欠損値を検出または置換します。 |
| `df.dropna(subset=["value"])` | 選択した列に欠損値がある行を除外します。 |

すべての操作は新しいイミュータブルな `DataFrame` を返します。列名はリテラルである必要があり、ブールマスクはフィルタリング対象のフレームから作成されたものである必要があります。

## SQL クエリ

`query<T>` を使用すると、1 つ以上の型付きレコードリストに対して SQL を実行し、型チェック済みの `List<T>` を取得できます。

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

結果行をフィルタリングするには **最小単語数**（Minimum Words）を変更してください。SQL 文字列内で `{value}` を使用するとパラメータを安全にバインドでき、`SqlIdent(name)` を使用すると動的な識別子をクォートできます。`query<Caption>` は返された列が `Caption` と一致することを検証します。NULL 許容列には `Option<T>` を使用し、行の順序が重要な場合は必ず `ORDER BY` を使用してください。
