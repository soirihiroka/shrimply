# データ型

組み込み型には、`Number`、`Bool`、`String`、`Color`、数値単位、`Fraction`、`Element`、`Font`、`Random`、`Option<T>`、`List<T, N>`、`Array<T>`、`Dict`、`Data`、`DataFrame`、`Curve`、`Texture`、レコード、列挙型（enum）、リテラル共用体が含まれます。

複合型およびドメイン型の詳細な API：

- [コレクション](types/collections.md) — `List<T, N>`、スライス、`Array<T>`、`Dict`、`Counter`、`ChainMap`、`OrderedDict`
- [DataFrame と SQL](types/dataframes-and-sql.md) — `DataFrame`、`Series`、および型付きの `query<T>` SQL クエリ
- [色](types/colors.md) — 色空間、混色、知覚的な調整、および変換
- [カーブ](types/curves.md) — キーフレーム付きカーブと幾何パス
- [テクスチャ](types/textures.md) — `Texture` の作成、フィルター、マスク、および合成

## 数値、単位、および厳密な演算

- **厳密な算術演算:** 数値と時間にはオーバーフローチェック付きの有理数演算が使用されるため、タイムラインに浮動小数点の誤差が蓄積することはありません。`Fraction(num, den)` は `.numerator` と `.denominator` を公開しています。
- **期間（Duration）:** `0.5s`、`250ms`、`7m`、`4m1s`、`1s250ms`（複合単位は `m`、`s`、`ms` の降順で指定します）。
- **レイアウトと角度:** `pt`、`px`（`96px == 72pt`）、`%`、`deg`。一致しない単位を組み合わせると明示的にエラーになります。
- **ベクトルと行列:** 数値の `List` は要素ごとの算術演算、`dot`、`norm`、`cross`、`concat(a, b)` をサポートします。行優先のネストされたリスト（`List<List<Number, 3>, 2>`）は行列の `*`、`transpose`、`inverse`（最大 64×64）をサポートします。

### スカラーのキャストと変換

関数呼び出しでは最初に完全な型一致を試み、次に引数ごとにサポートされているスカラーキャストを 1 つ許可します（たとえば、`Number` パラメーターに `"1.5"` を渡すなど）。無効な文字列は変換エラーで失敗します。

- `Duration` は、`Number` パラメーターに渡された場合、`Number` 式から返された場合、または `2 + 500ms` や `500ms < 1` のような算術演算・比較に混在した場合に、厳密な秒数に変換されます。期間を数値でスケーリングすると `Duration` が返され、2 つの期間を除算すると無次元の比率が返されます。
- `Duration` パラメーターに渡された `Number` は秒数として解釈されます（`wait(0.5)` は `500ms` 待機します）。
- `Number` または `Duration` を `String` パラメーターに渡すと、`str(value)` と同様にフォーマットされます（デフォルトの期間の書式は `"1s500ms"` のような秒とミリ秒、または `"1/3s"` のような厳密な分数になります）。2 つの節が同じ数のキャストを必要とする場合、Ebi は文字列変換が少ない方を優先します。

明示的なコンストラクタとパーサー：

- `float(value)` — 小数または期間の文字列を解析し、期間を秒数に変換します。
- `int(value)` — 整数または期間の文字列を解析し、数値をゼロ方向に切り捨て、真偽値を `0` または `1` に変換します。
- `bool(value)` — ゼロ／非ゼロの数値、および `"false"`／`"true"` の文字列を変換します。
- `Duration(value)` — 秒数を変換するか、`"1s500ms"` のような単位付きの文字列を解析します。
- `try_int`、`try_float`、`try_bool`、`try_duration` — 解析が失敗する可能性がある場合に `Option<T>` を返します。
- `str(value, format=...)` — 任意の値をテキストとしてフォーマットします。

## 文字列と書式設定

通常の文字列では、`f` プレフィックスなしで式や Python スタイルの書式指定を補間できます。生文字列 `r"..."` は標準のエスケープ（`\n`、`\"`）を保持しつつ波括弧をリテラルとして扱います。波括弧を二重に書くとリテラルの波括弧になります。三重引用符（`"""..."""` / `'''...'''`）は複数行のテキストを保持します。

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

`str(value, format="08b")` も同じフォーマッターを使用します（`b`、`o`、`x`、`X`、`d`、`c`、`f`、`F`、`e`、`E`、`g`、`G`、`%`、`conversion="s"|"r"|"a"`、配置、埋め文字、符号、精度に対応。ロケール `n` は拒否されます）。

文字列メソッドは Unicode スカラー値単位で動作します：`len()`（または `len(text)`）、`trim()`、`split(separator)`（空でない区切り文字を指定し、空の要素も保持されます）、`replace(from, to)`、および `pad_start` / `pad_end` / `pad_center(width, fill?)`（1 文字の埋め文字を指定可能、デフォルトはスペース）。

## レコード、列挙型、オプション、および共用体

レコード型は構造的（structural）であり、`&` と `-` で合成できます：

```ebi
type RunInfo = { run: String, n: Number }
type Measurements = { x: Number, y: Number }
type Sample = RunInfo & Measurements
type Coordinates = Sample - RunInfo
```

- **列挙型（Enum）** はペイロードと網羅的な [`match`](syntax.md#match-statements) をサポートします。
- **`Option<T>`** は省略可能な値（`Some` / `None`）を表します。値を取り出すかデフォルト値にフォールバックするには `option.unwrap(default)` を使用します。
- **文字列リテラル共用体** は閉じた選択肢の集合を定義し、`type` で名前を付けることができます：

```ebi-demo
type Variant = "before" | "after"
fn select_variant(variant: Variant): Variant { return variant }
select_variant("before")
```

標準ライブラリは `Easing` と `EditAnimation` を提供しており、`type AnimationType = "type" | "morph"` のように範囲を絞ったエイリアスを定義することもできます。

## 乱数値

`Random(seed=42)` は決定論的な乱数ソースを作成します（シードのデフォルトは `0` です）。シードとサンプルインデックスは非負の 64 ビット整数です。各メソッドは明示的なサンプルインデックスを受け取るため、どの順序でサンプリングしても同一の結果が得られます：

```ebi-demo
let rng = Random(seed = 42)
let x = rng.number(0, min = -40%, max = 40%)
let count = rng.integer(1, min = 1, max = 5)
let visible = rng.chance(2, probability = 0.75)
let direction = rng.choose(3, [-1, 1])
{x=x, count=count, visible=visible, direction=direction}
```

`number` と `integer` は `min` を含み `max` を含みません。境界を指定しない場合、`number` は `[0, 1)` の範囲でサンプリングします。パーセンテージ、期間、または角度を直接サンプリングするには、一致する単位の境界を渡してください。`integer` は両方の境界が必須で、`chance` は `[0, 1]` の確率を受け取り、`choose` は空でないリストまたは配列から 1 つの要素を選択します。
