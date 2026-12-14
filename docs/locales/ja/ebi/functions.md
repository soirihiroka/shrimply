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

通常の束縛引数は部分関数の作成時にサンプリングされますが、束縛された `sig` 引数はライブのまま維持されます。部分関数は引数として渡したり、返したり、レコードやリストに格納したり、[GPU 関数](#gpu-functions) に渡したりできます。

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

## GPU 関数

`ctx: ShaderContext` を受け取り `Color` を返す Ebi 関数は、`ShaderTexture` または `Material.shader` を通じて GPU 上でテクセル単位で実行できます。ユニフォーム変数やライブ `sig` 引数を名前で束縛するには、[部分適用](#partial-application) を使用します。

```ebi-demo-open
fn<sig> rings(ctx: ShaderContext, sig phase: Number, shadow: Color, tint: Color): Color {
    let x = ctx.aspect * (2 * ctx.u - 1) - 0.26 * cos(phase)
    let y = 2 * ctx.v - 1 - 0.26 * sin(phase)
    let distance = hypot(x, y)
    let wave = 0.5 + 0.5 * cos(20 * distance - 3 * phase)
    let glow = wave * wave / (1 + 1.15 * distance * distance)
    return Rgb(
        lerp(shadow.to_rgb().red, tint.to_rgb().red, glow),
        lerp(shadow.to_rgb().green, tint.to_rgb().green, glow),
        lerp(shadow.to_rgb().blue, tint.to_rgb().blue, glow),
    )
}

fn<sig> plasma(ctx: ShaderContext, sig phase: Number): Color {
    let x = ctx.aspect * (2 * ctx.u - 1)
    let y = 2 * ctx.v - 1
    let flow_x = x + 0.38 * sin(2 * y + 0.95 * cos(3 * x + phase))
    let flow_y = y + 0.33 * cos(2.4 * x - 0.95 * sin(3 * y - phase))
    let current = sin(3.8 * flow_x + 2.6 * flow_y + 1.4 * sin(2.7 * flow_y - phase))
    let shear = cos(1.7 * flow_x - 4.6 * flow_y + 1.2 * sin(2.1 * flow_x + phase))
    let seam = sin(4.5 * flow_y + 2.4 * flow_x + 1.6 * current)
    let glow = 0.5 + 0.24 * current + 0.18 * shear + 0.08 * seam
    let rim = 1 - abs(seam)
    let hue = TAU * (0.56 + 0.89 * glow - 0.21 * shear)
    let highlight = glow * glow * (0.6 * glow + 0.18 * rim * rim)
    let chroma = 0.5 * glow * (1 - highlight)
    return Rgb(
        highlight + chroma * (1 + cos(hue)),
        highlight + chroma * (1 + cos(hue - TAU / 3)),
        highlight + chroma * (1 + cos(hue + TAU / 3)),
    )
}

mut progress = 0
sig phase = TAU * progress
let ripple_shader = rings(phase = phase, shadow = Color("dark4"), tint = Color("blue1"))
let plasma_shader = plasma(phase = phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = plasma_shader)}/>
    </Box>
</Box>
animate(progress, to = 1, duration = 6s, ease = "linear")
```

### `ShaderContext` とサポートされるサブセット

- `ctx.u`、`ctx.v`、`ctx.uv` は、左上を基準とした正規化座標を返します。
- `ctx.resolution` はテクスチャのピクセルサイズ、`ctx.aspect` は幅を高さで割った値、`ctx.dpi` はビューポートの DPI を返します。
- 束縛された引数は型チェックされたままになり、束縛された `sig` 引数はフレームごとにサンプリングされて GPU テクスチャを自動的に更新します。
- `ShaderTexture` で `size` を省略すると `Image` フレームのピクセル寸法に一致し、`size` を渡すと固定解像度の [Texture](types/textures.md) になります。
- サポートされる束縛入力型：単位なしの `Number`、`Bool`、`Color`、および固定長数値リスト。
- サポートされる本体構文：算術演算、比較、`let`、`if`、`return`、定数リストのインデックス参照、`Rgb`、リテラル `Color`、RGB チャンネル読み取り、サポート対象の数学関数、および純粋なヘルパーへの直接呼び出し。GPU 評価では 32 ビット浮動小数点数が使用されるため、正規化された有限の色チャンネル値を返してください。

### CPU と GPU での数学演算

通常の Ebi コードと、テクスチャ、マテリアル、頂点、フラグメントの各シェーダーでは、スカラー演算およびベクトル演算を共有できます。スカラー演算には `fract`、`lerp`、`smoothstep`、`clamp`、および三角関数が含まれます。ベクトル演算には `dot`、`norm`、`normalize`、`cross` が含まれます。シェーダーベクトルには 2〜4 個の数値からなる固定長リストを使用し、`cross` には 3 個の数値を使用します。ゼロベクトルを正規化するとゼロが返ります。

どちらの勾配ノイズ関数も 2 要素の `List<Number, 2>` を受け取り、`[value, dx, dy]` を返します。ここで `dx` と `dy` は入力座標に対する解析的偏導関数です。これらは通常の Ebi コードと、メッシュの頂点・フラグメントシェーダーの両方で使用できます。

| 関数 | 格子と補間 |
| --- | --- |
| `perlin_noise([x, y])` | 正方格子上で 5 次補間を用いる改良版パーリンノイズ。 |
| `simplex_noise([x, y])` | 三角格子上で放射状減衰を用いるシンプレックス勾配ノイズ。 |

### WGSL の書き出し

`shader_wgsl(shader = ripple_shader)` は、GPU パスを実行せずに生成された WGSL コンピュートソースを返します。WebGPU ホストはグループ 0 バインディング 0 に RGBA8 ストレージテクスチャをバインドし、8×8 ワークグループでディスパッチします。バインディング 1 は読み取り専用のパックされた 32 ビット浮動小数点数バッファで、先頭に DPI が配置され、その後に生成ソースで指定されたオフセットで束縛引数が続きます（`Bool` は 0/1、`Color` はストレート sRGBA チャンネルを使用します）。
