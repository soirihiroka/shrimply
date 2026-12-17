# 関数

関数に型付きの引数と戻り値の型を指定し、名前または [XML タグ構文](syntax.md#xml-tag-syntax) を使って呼び出します。

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

ジェネリック関数は、型引数のデフォルト値（`<T = Data>`）と制約（`<T: Numeric>`）をサポートしています。型引数は宣言順に渡すか、`choose<Right = String>(...)` のように名前で指定します。位置引数は名前付き引数より前に記述します。省略された型引数は型推論されるか、宣言されたデフォルト値が使われます。ジェネリック型エイリアスも名前付き引数を受け付けます。

## 純粋関数とケーパビリティ

関数はデフォルトで純粋（pure）です。引数、不変な外側の `let` 値、および純粋なヘルパー関数を読み取ることができ、ローカルの一時変数を変更できます。外側の状態を読み書きしたり、ライブシグナルを受け取ったり、外部の読み取りを実行したりするには、宣言に明示的なケーパビリティが必要です。

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` は、可変な引数および観測可能な書き込みを許可します。
- `sig` は、ライブシグナル引数およびシグナルの戻り値を許可します。
- `ref` は、外側の可変状態やシグナル状態、または外部リソースの読み取りを許可します。

ケーパビリティは関数の型の一部であり（`fn (value: Number): Number` や `fn<ref> (): Number` など）、呼び出し元は呼び出し先が必要とするすべてのケーパビリティを許可している必要があります。ブール値の `assert(condition, message=...)` と読み取り専用のデータクエリは純粋です。

## シグナル引数と戻り値

通常の引数は、呼び出し時の現在値をサンプリングします。値をライブのまま維持するには、引数と戻り値の型に `sig` を付け、関数に `<sig>` ケーパビリティを与えます。

```ebi
fn<sig> twice(sig value: Number): sig Number {
    return value * 2
}

mut count = 1
sig doubled = twice(count)
let saved = doubled
count = 2
assert(doubled == 4)
assert(saved == 2)
```

`sig` 引数は定数も受け付けます。ライブリストを返すには `: sig List<Number>` と記述します。

## 無名関数

無名関数は同じ型付き引数と戻り値の構文を使用し、レキシカル束縛をキャプチャします。

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## 部分適用

単一節の関数に対して、必須引数を少なくとも 1 つ残した状態で 1 つ以上の名前付き引数を指定すると、残りの引数を受け取る新しい関数が作成されます。Ebi は束縛された引数を即座に型チェックします。すべての必須引数が指定されると、Ebi はその関数を呼び出し、省略されたオプション引数にはデフォルト値を補います。

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

通常の束縛引数は部分関数の作成時にサンプリングされますが、束縛された `sig` 引数はライブのまま維持されます。部分関数は引数として渡したり、返したり、レコードやリストに格納したり、[GPU シェーダー](graphics/shaders.md) に渡したりできます。

## ガード付き関数節

関数では、文字列リテラルや数値の精緻化（refinement）によって選択される、互いに素な複数の節を宣言できます。

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int` は `Number` の整数精緻化型です。比較では単位が一致している必要があります（`Duration <= 1s` など）。節のドメインは証明可能な形で互いに素でなければなりません。重複する節はソース順で解決されるのではなく、コンパイルエラーになります。

## 関数のドキュメント

関数宣言の直上に連続した `#` または `##` コメント行を記述すると、その関数のドキュメントになります。言語サーバーはホバー、補完、シグネチャヘルプで Markdown の概要を表示します。引数には `@param`、戻り値には `@returns`、例には `@example` を使用します。

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

オーバーロードされた節ごとに説明を記述する場合は、それぞれの節の直上に個別のドキュメントコメントを書きます。
