# シェーダー

2D テクスチャ、ボックスマテリアル、プログラマブル 3D メッシュ向けに WebGPU シェーダーへ
コンパイルされる型付き Ebi 関数を記述し、[部分適用](../functions.md#partial-application)を使って
定数やライブ `sig` ユニフォームを名前でバインドします。

## 2D ピクセルシェーダー

`ctx: ShaderContext` を受け取り `Color` を返す任意の純粋関数または `<sig>` Ebi 関数は、
`ShaderTexture(shader=...)` や
[`Material.shader(shader=...)`](materials-and-effects.md#surface-materials) を駆動できます：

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
let ripple_shader = rings(phase=phase, shadow=Color("dark4"), tint=Color("blue1"))
let plasma_shader = plasma(phase=phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader=ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader=plasma_shader)}/>
    </Box>
</Box>
animate(progress, to=1, duration=6s, ease="linear")
```

### `ShaderContext` とシェーダーサブセット

- `ctx.u`、`ctx.v`、`ctx.uv` は左上隅からの `0..1` 正規化座標です。
  `ctx.resolution` はピクセル単位の `[width, height]`、`ctx.aspect` は `width / height`、
  `ctx.dpi` はビューポートの DPI です。
- `ShaderTexture(shader=...)` で `size` を省略すると、表示する [`Image`](../elements/media.md)
  のピクセルサイズに自動的に一致します。`size=[w, h]` を渡すと固定サイズの
  [`Texture`](textures.md) をベイクできます。
- 単位なしの `Number`、`Bool`、`Color`、固定長の数値 `List`。
  バインドされた `sig` 引数はフレームごとに再サンプリングされます。
- 四則演算、比較、`let`、`if`、`return`、定数インデックスによるリスト参照、`Rgb`、
  リテラル `Color`、`.to_rgb()` のチャンネル読み取り、共有数学関数、および純粋ヘルパー関数の呼び出し
  （GPU 上で 32 ビット浮動小数点数として評価されます）。
- `shader_wgsl(shader=ripple_shader)` は、GPU パスを実行せずにコンパイル済み WGSL
  コンピュートシェーダーのソース文字列を返します。

## CPU と GPU で共有される数学演算とノイズ

通常の Ebi 式と GPU シェーダーでは、スカラー演算（`fract`、`lerp`、`smoothstep`、`clamp`、三角関数）、
2〜4 要素の数値リストに対するベクトル演算（`dot`、`norm`、`normalize`、および 3 要素の `cross`。
ゼロベクトルを正規化するとゼロを返します）、および解析的導関数付きの 2D グラデーションノイズを共有しています：

| 関数 | 戻り値 | 格子と補間 |
| --- | --- | --- |
| `perlin_noise([x, y])` | `[value, dx, dy]` | 正方格子上で 5 次補間を用いる改良版 Perlin ノイズ。 |
| `simplex_noise([x, y])` | `[value, dx, dy]` | 三角格子上で放射状減衰を用いる Simplex グラデーションノイズ。 |

## 3D メッシュシェーダー

[`Mesh3D`](../elements/scenes.md#3d-scenes-and-geometry) は 4 つのオプション GPU ステージに対応しており、
既存メッシュの変位・シェーディングだけでなく、GPU 上での頂点と三角形のプロシージャル生成も行えます。
フラグメント出力が常に完全不透明である場合は、`opaque=true` を設定して透過パスを省略できます。

| `Mesh3D` パラメータ | コンテキストパラメータ | 戻り値の型 | 用途 |
| --- | --- | --- | --- |
| `vertex` | `ctx: VertexContext`（`{position: List<Length, 3>, normal: List<Number, 3>}`） | `List<Length, 3>` または `{position: List<Length, 3>, varying: V}` | オブジェクト空間の頂点を変位させ、必要に応じて最大 8 成分の補間済み varying 値を出力します。 |
| `fragment` | `ctx: FragmentContext`（`{position, normal, front_facing: Bool, pixel_size: Length}`）および任意の `varying: V` | `Color` | 各フラグメントをシェーディングします。最大 4 個の [`Texture`](textures.md) 引数をバインドし、`tex.sample(uv, repeat_x=...)` を呼び出せます。 |
| `generate_vertex`（`vertex_count` と併用） | `ctx: MeshIndex`（`{index, vertex_count, triangle_count}`） | `MeshVertex`（`{position: List<Length, 3>, normal: List<Number, 3>}`） | CPU から頂点リストをアップロードせずに、GPU 上でメッシュ頂点をプロシージャルに生成します。 |
| `generate_triangle`（`triangle_count` と併用） | `ctx: MeshIndex`（`{index, vertex_count, triangle_count}`） | `List<Number, 3>` | GPU 上で 0 始まりの頂点インデックスの 3 つ組 `[i0, i1, i2]` を出力します。 |

### 頂点とフラグメントの変形

```ebi-scene
../scenes/mesh_ball.ebi
```

### GPU によるプロシージャルメッシュ生成（海面）

`generate_vertex` と `generate_triangle` を用いて GPU 上で生成されるプロシージャル海面メッシュ：

```ebi-scene
../scenes/mesh_shaders.ebi
```

[シーンソース](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Blender ノイズオクターブ](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
