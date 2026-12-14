# コレクション

リストと辞書は永続的であり、スナップショット間でストレージを共有します。すべての編集操作は新しい値を返し、既存の参照は以前の内容を保持します。

`value.len()` と `len(value)` は、文字列、リスト、配列、辞書、データオブジェクト/配列、DataFrame、およびシリーズに対して互換的に使用できます。要素の検索も、`items.get(0)` や `data.keys()` のようにレシーバ構文を使用します。

## 型におけるリスト長

`List<T, N>` はちょうど `N` 個の要素を持つリストを表します。`N` を省略したり `_` を記述したりすると、長さは未指定になります。

```ebi
let values = [1, 2, 3]                 # List<Number, 3>
let triple: List<Number, 3> = values
let arbitrary: List<Number> = values
let also_arbitrary: List<Number, _> = values
type Pair<T> = List<T, 2>
```

型チェッカーは、代入、呼び出し、戻り値、および型付き読み取り全体で既知の長さを強制します。`map`、`scan`、`sort`、`reverse` は長さを保持し、`zip` は短い方の長さを採用し、`concat` は長さを加算します。

## リスト操作

リストメソッドは新しいイミュータブルなリストを返し、名前付き、ジェネリック、ガード付き、または匿名のコールバックを受け取ります。たとえば、`[1, 2].append(3).len()` は `3` に評価されます。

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

| メソッド | 動作 |
| --- | --- |
| `append(v)` / `appendleft(v)` / `pop()` / `popleft()` | リストの両端に対するデック（deque）スタイルの編集。 |
| `get(index)` / `replace_at(index, value)` | 安全な読み取り（`Option`）またはイミュータブルな要素の置き換え。 |
| `map(callback)` / `flat_map(callback)` | 各要素を変換します。`flat_map` は返されたリストを連結します。 |
| `filter(callback)` | 述語が `true` を返す要素を残します。 |
| `reduce(callback)` | 先頭の要素から順に結合します（空のリストでは失敗します）。 |
| `fold(initial, callback)` | 明示的な初期値から結合します。 |
| `scan(initial, callback)` | 各要素の処理後のアキュムレータを返します（長さは維持されます）。 |
| `any` / `all` / `find` / `position` | 短絡評価を行う述語（`find` と `position` は `Option` を返します）。 |
| `enumerate()` / `zip(other)` | `{index, value}` または `{left, right}` のレコードを返します（`zip` は短い方のリストで停止します）。 |
| `take(count)` / `drop(count)` / `slice(start=..., end=..., step=...)` | スライス構文と同じルールでサブリストを選択します。 |
| `reverse()` | 元のリストを変更せずに順序を反転します。 |
| `sort(key=..., reverse=false)` | 安定ソート。任意のスカラー `key` 関数は要素ごとに 1 回評価されます。 |
| `unique(key=...)` | 各スカラーキーの最初の出現を入力順で残します。 |
| `bisect_left(value, lo=..., hi=...)` | 昇順にソートされた入力において、等しいキーの前に挿入するインデックス。 |
| `bisect_right(value, lo=..., hi=...)` | 昇順にソートされた入力において、等しいキーの後に挿入するインデックス。 |

## スライスと配列

リストまたは `Array<T>` をスライスするには `items[start:end:step]` を使用します。終端は排他的（含まれない）であり、いずれの境界も省略可能で、負の境界は末尾から数え、負のステップは逆方向に進みます。デフォルトのステップは `1` です（ステップに 0 を指定するとエラーになります）。

```ebi
let items = [0, 1, 2, 3, 4]
let middle = items[1:4]      # [1, 2, 3]
let tail = items[-2:]        # [3, 4]
let every_other = items[::2] # [0, 2, 4]
let reversed = items[::-1]   # [4, 3, 2, 1]
```

連続したスライスはコレクションのストレージを共有します。`Array<T>` の場合、スライスは最初の軸に沿って動作し、残りの次元を保持します。

## Dict、Counter、ChainMap、および OrderedDict

- **`Dict`** は文字列キーを使用します。編集には `with_key(key, value)` と `without_key(key)` を使用し、存在しない可能性のあるキーには `get(key)`（`settings.get("theme").unwrap(Data("light"))`）を使用し、非構造化 `Data` を型付きの値に変換するには `decode<T>` を使用します。

```ebi-demo
let settings = {"presentation": {"title": "Daily readings"}}
decode<String>(settings["presentation"]["title"])
```

- **`Counter`** は、文字列のリスト、文字列（文字単位でカウント）、または符号付きカウントの辞書を受け取ります。`Counter.count` は存在しないキーに対して `0` を返し、`Counter.update` と `Counter.subtract` は新しい辞書を返し、`Counter.total` は負のカウントを含め、`Counter.elements` は正のカウントを持つキーを繰り返し、`Counter.most_common` は `{key, count}` レコードを返します（同数の場合は辞書のキー順で解決されます）。

```ebi-demo
let counts = Counter(["blue", "red", "blue", "green", "blue", "red"])
let updated = Counter.subtract(counts, ["red", "green"])
Counter.most_common(updated, 2)
```

- **`ChainMap`** は辞書のリストを先頭から末尾へ順に検索します（`ChainMap.get`、`ChainMap.flatten`）。より優先度の高いレイヤーを追加するには `appendleft` を使用します。
- **`OrderedDict`** は挿入順に並んだ `keys` と `entries` を保持し、`OrderedDict.get`、`set`、`remove`、およびキーを先頭に移動する `move_to_end(last=false)` を備えています。
