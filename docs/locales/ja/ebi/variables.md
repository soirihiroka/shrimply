# 変数

```ebi-demo-open
mut level = 0.25
let track_width = 252pt
sig bar_width = track_width * level
sig diameter = 32pt + 88pt * level
sig angle = 180deg * level

<Box flex-col items-center gap-12 x_align={Align.Center} y_align={Align.Center}>
    <Box width={track_width} h-120>
        <Box absolute width={diameter} height={diameter} rounded-full bg-green3
            position={[-25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
        <Box absolute w-84 h-54 rounded-6 bg-orange2 rotation={angle}
            position={[25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
    </Box>
    <Text font_size={36pt} font_weight={650} fill="light1">{level:.0%}</Text>
    <Box width={track_width} h-8 rounded-full bg-dark3>
        <Box absolute width={bar_width} h-full rounded-full bg-blue3
            x_align={Align.Start} y_align={Align.Center} />
    </Box>
</Box>

animate(level, to=0.9, duration=1.4s, ease="smootherstep")
animate(level, to=0.25, duration=1.4s, ease="smootherstep")
```


## バインディングとリアクティビティ

Ebi には 3 つのバインディング形式があります。

- `let` は、現時点の値の不変スナップショットを取得します。
- `mut` は、再代入したり `animate(...)` で駆動したりできる可変入力を作成します。
- `sig` は、他の入力から派生し、それらの入力が変化するたびに自動的に更新されるリアクティブシグナルを定義します。

標準名は保護されており、外側のバインディングをシャドーイングするとエラーになります。

要素の属性はライブ式を保持します。ライブの依存関係ではなくスナップショットが必要な場合は `let saved = level` を使用してください。シグナル式は純粋である必要があり、2 つのアニメーションが同じ `mut` 入力に同時に書き込むことはできません。

関数でライブシグナルを渡したり返したりする方法については、[シグナルの引数と戻り値](functions.md#signal-parameters-and-returns)を参照してください。キーフレームによるシグナルアニメーションについては、[カーブ](types/curves.md)を参照してください。

## リフレクト入力

`reflect(default, key=..., label=...)` はモジュールスコープで型付きのランタイム入力を公開し、Shrimply のインスペクター、ブラウザーのプレイグラウンド、または [CLI](cli.md#reflected-input-overrides) から値を調整できるようにします。

```ebi-demo
let title = reflect("Opening titles")
let accent = reflect(Color("blue3"), key="palette.accent", label="Accent Color")
let max_lines: Option<Number> = reflect(None)
let opacity: Percent<0%, 100%, 5%> = reflect(50%)
let style = { fill=reflect(Color("light1")), radius=reflect(12pt) }
{title=title, colors=[accent, style.fill], max_lines=max_lines, opacity=opacity, style=style}
```


### 境界付きの数値型と単位型

`Percent<0%, 100%, 5%>` は、最小値（境界を含む）、最大値（境界を含む）、およびインスペクターのコントロールステップをこの順序で宣言します。3 つの引数はすべて基本型の単位を使用します（たとえば、再生速度には `Number<0.25, 3, 0.05>`、遅延には `Duration<0s, 2s, 50ms>` を使用します）。境界内であれば `53%` のような明示的な値も有効であり、Ebi はデフォルト値と上書き値の両方で境界をチェックします。

任意の引数に名前を付けて個別に設定することもできます。たとえば、`Length<step=1pt>` は長さに境界を設けず、インスペクターのコントロールに 1 pt 単位の増減ステップを設定します。`Length<12pt, step=1pt>` は最小値も設定します。省略された境界および増減ステップには、基本型の設定が使用されます。

### リフレクションのルール

- デフォルトのキーは `relative/file.ebi::variable_name`（および `style.fill` などのネストされたフィールドパス）です。変数名を変更しても保存された上書き値を維持するには、明示的に `key="..."` を設定してください。キーが重複するとエラーになります。
- `reflect` はヘルパー関数、ループ、分岐の外にあるモジュールスコープで一度だけ実行される必要があります。`sig` 宣言では初期化子全体が `reflect` でなければなりません。計算は別のシグナルに記述してください。

### クリップ間で値を共有する

Shrimply では、`let gain = reflect(100)` によりクリップに編集可能な定数を持たせられます。入力が他のソースからの接続も受け取れるようにしたい場合は、`sig level = reflect(0.25)` を使います。デフォルト値は、上書きするかソースを接続するまでローカル値として使われます。

トップレベルの `let` または `sig` に `export` を付けると、その値を他のクリップへ公開できます。たとえば、次のシーンは変化する数値と編集可能な色をエクスポートします。

```ebi
export let accent = reflect(Color("red"))
mut progress = 0
export sig wave = progress * 0.5
<Box w-100 h-100 fill={accent} opacity={wave}/>
animate(progress, to=1, duration=2s)
```

受け取り側クリップの **Signals** インスペクターで、入力の **source** メニューから互換性のあるエクスポートを選択します。このメニューには同じシーケンス内のシーンと[プロパティエクスプレッション](expressions.md)が表示され、循環参照を作る接続は除外されます。Shrimply はソースクリップ自身のクロックを使って現在のシーケンス時刻でソースをサンプリングします。接続を解除してローカル値に戻すには **Local** を選択します。見つからないエクスポートは、接続を解除するか別のソースを選ぶまで **Unavailable** と表示されます。
