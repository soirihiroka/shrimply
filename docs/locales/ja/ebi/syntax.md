# 構文

## 文、ブロック、およびコメント

* ブロックには波括弧 `{ ... }` を使用します。インデントは見た目上の装飾に過ぎません。
* 文の終わりにはセミコロン、または次のトークンが文を継続できない位置での改行を使用します。`(` または `[` で始まる新しい行は呼び出し式またはインデックス式の継続とみなされるため、そこで別の文を開始したい場合はセミコロンを使用してください。
* 戻り値は `return` と同じ行に書くか、複数行にわたる値の場合はその行で丸括弧を開いてください。値のない `return` は `Unit` を返します。
* 文字列の外側にある `#` から行末までがコメントになります（16進数カラーは `Color("#3584e4")` のように引用符で囲む必要があります）。関数の直前に連続して書かれた `#` または `##` の行は、[関数ドキュメント](functions.md#function-documentation)になります。
* 名前付き引数とレコード値には `=` を使用します（`wait(duration=1s)`、`{ field = value }`）。コロンは型宣言（`name: Type`）や辞書エントリの区切り（`{"key": value}`）に使用します。
* シグネチャでは、`?` が省略可能な引数を表します（`name?: String`）。
* `"home" / "user"` は、ホストプラットフォームのパス規則に従ってパスセグメントを結合します（Unixでは `"home/user"`、Windowsでは `home\user`）。

## 条件分岐

条件分岐には `if ready { ... }` または `if (ready) { ... }` を使用し、`else if` で分岐を連鎖させます。値を選択するには `ready ? 1 : 0` を使用します。選択された分岐のみが実行されます。`a ? 1 : b ? 2 : 3` のような入れ子の条件式は `a ? 1 : (b ? 2 : 3)` としてグループ化されます。

## match 文

文字列または列挙型（enum）の値で分岐するには `match` を使用します。各 `case` にはブロックがあり、一致するブロックのみが実行されます。列挙型のバリアントのペイロードは `case Variant(binding) { ... }` で束縛します。残りのすべての値を受け取るには末尾に `case _` を使用します。制約のない `String` の場合はフォールバックが必須です。

```ebi-demo
fn priority(status: String): Number {
    match status {
        case "urgent" { return 0 }
        case "normal" { return 1 }
        case _ { return 2 }
    }
}
priority("urgent")
```

## ループとモジュール

* `for item in collection { ... }` と `repeat count { ... }` は、回数が有限な準備用ループを実行します。再帰は許可されていません。
* `import` は現在のモジュールからの相対パスでモジュールを解決し、循環参照をチェックします。インポートされたモジュールが自動的にアニメーションを再生することはありません。

## XML タグ構文

XML タグは、組み込みの[要素](elements.md)やユーザー定義の[関数](functions.md)など、任意の関数を名前付き引数で呼び出します。関数は任意の型を返すことができます。

```ebi-demo
fn badge(numeric: Number, mode: "short" | "long", label: String, active: Bool): String {
    return "{label} {numeric} {mode} {active}"
}

<badge numeric-1 mode-short label="Take" active />
```

* 値なしの `active` は `true` を渡し、`Bool` 引数を省略すると `false` が渡されます。計算された値を渡すには `active={expression}` を使用します。
* 数値引数には `numeric-1`、負の値には `numeric--1`、あるいは `width-24pt` のように単位付きの記述を使用できます。
* 文字列リテラル共用体の選択肢には `mode-short` を使用できます。制約のない `String` には `label="Take"` のように記述します。
* スタイルユーティリティも同じパラメーター名にマッピングされます。たとえば、`w-24` はポイント単位の `width` 引数を渡します。

タグの間にネストされた内容は `children` リストとして渡されます。要素リスト内のプレーンテキストは `Text` 要素になります。代わりに `String` 値を渡すには、文字列式を波括弧で囲みます（`{"hello"}`）。ジェネリック関数は引数と子要素から型引数を推論するか、タグ上で明示的な型引数を受け取ります：

```ebi-demo
fn collect<T>(children: List<T>): List<T> { return children }
fn identity<T>(value: T): T { return value }

<collect>
    <identity<Number> value-3 />
    {4}
</collect>
```

インラインの子関数は、アニメーション化されたプロパティを持つ固定の要素を返すことができます。それらの値を `sig` パラメーターとして渡し、子要素のプロパティで使用してください。
