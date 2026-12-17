# マテリアルとエフェクト

`material=...` で [`Box`](../layout.md) に物理的またはプロシージャルな質感を与えたり、
`effects=[...]` で視覚レイヤーにレンダリング後の GPU ピクセル調整を適用したりできます。

## 表面マテリアル

`Box` はレイアウト属性や角の属性とあわせて 1 つの `Material` を受け取ります
（滑らかなスーパー楕円（スクワークル）角には `corner_style="continuous"` を使用します）：

```ebi-demo-open
fn<sig> sheen(ctx: ShaderContext, sig sweep: Number, shade: Color, shine: Color): Color {
    let light = max(0, 1 - 4 * abs(ctx.u - 0.45 * ctx.v - sweep))
    return Rgb(
        lerp(shade.to_rgb().red, shine.to_rgb().red, light),
        lerp(shade.to_rgb().green, shine.to_rgb().green, light),
        lerp(shade.to_rgb().blue, shine.to_rgb().blue, light),
    )
}

mut progress = 0.12
sig sweep = -0.42 + 1.46 * progress
let glass = Material.glass(blur=4pt, refraction=14pt, tint=Color("yellow1").alpha(24%))
let highlight = sheen(sweep=sweep, shade=Color("dark4"), shine=Color("blue1"))

<Box w-full h-full p-14 gap-10 flex-row items-center fill="dark4">
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Glass</Text>
        <Box w-full h-108 rounded-14 flex-row items-center justify-center fill="dark3" overflow="hidden">
            <Box absolute w-full h-full p-6 gap-5 flex-row>
                <Box flex-1 h-full rounded-3 fill="orange1"/>
                <Box flex-1 h-full rounded-3 fill="blue2"/>
                <Box flex-1 h-full rounded-3 fill="green1"/>
                <Box flex-1 h-full rounded-3 fill="purple2"/>
                <Box flex-1 h-full rounded-3 fill="yellow1"/>
            </Box>
            <Box w-76% h-66% rounded-18 corner_style="continuous" material={glass}/>
        </Box>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous"
            material={Material.marble(color=Color("green1"), vein=Color("green5"), contrast=0.65)}/>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader=highlight)}/>
    </Box>
</Box>

animate(progress, to=1, duration=1.8s, ease="linear")
wait(350ms)
```

| マテリアル | パラメータと挙動 |
| --- | --- |
| `Material.glass(blur?, refraction?, tint?)` | 同一レイヤー内で先に描画された内容を屈折・ぼかし処理し、背景の明るさに反応するハイライトの縁とベベルを描画します（`blur` と `refraction` はポイント単位、`tint` のアルファ値が色味の強さを決めます）。 |
| `Material.paper(color?, grain?, scale?, seed?)` | 微細な繊維と穏やかなグラデーションノイズ（`grain` は `0..1`、`scale` は `0.01..100`）。整数の `seed` は決定論的に同じ模様を再現し、小数の `seed` は隣接するパターン間をクロスフェードします。 |
| `Material.eggshell(color?, grain?, scale?)` | 粒状感の下に柔らかな色調の変化があるマットな質感で、`color`・`grain`・`scale` を `paper` と共有します。 |
| `Material.marble(color?, vein?, contrast?, scale?)` | 柔らかな脈模様のある石材（`color` と `vein` の既定値は `light1` と `light5`、`contrast` は `0..1` で既定値 `0.35`、`scale` は `0.01..100`）。 |
| `Material.hatches(color?, density?, angle?, width?, crosshatch?, length?, roughness?)` | ボックスの `fill` の上に重ねて描画されるインクのストローク束（既定値：100pt あたり `50` 本、幅 `0.45pt`、角度は約 `45deg`、`roughness` は `0..1`、`crosshatch=false` で単一の主方向に制限）。 |
| `Material.shader(shader)` | ボックス表面全体で [2D ピクセルシェーダー](shaders.md#2d-pixel-shaders)（`ShaderContext -> Color`）を評価し、バインドされた `sig` 引数が変化するとリアルタイムに更新されます。 |

### 紙、エッグシェル、ハッチング

表面の質感は、その `Box` が平行移動や回転をしてもボックス自身に固定されたまま追従します：

```ebi-demo-open
let blue = Color("blue1")
mut seed = 0
sig animated_paper = Material.paper(color=blue, seed=seed)
let ink = Color("dark4").alpha(72%)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Animated paper</Text>
        <Box w-full h-134 rounded-6 material={animated_paper}/>
    </Box>
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-134 rounded-6 material={Material.eggshell(color=blue)}/>
    </Box>
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-134 rounded-6 fill="light2" material={Material.hatches(color=ink)}/>
    </Box>
</Box>

animate(seed, to=2, duration=2.4s, ease="linear")
animate(seed, to=0, duration=2.4s, ease="linear")
```

## GPU ピクセルエフェクト

[`Image`](../elements/media.md)、[`Video`](../elements/media.md#video)、`Material` 付きの `Box`、
または [`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry) レイヤー全体の
`effects=[...]` に最大 8 個の `Effect` 値を渡せます。エフェクトはリスト順に GPU 上で実行され、
ライブシグナルを受け取ります：

```ebi-demo-open
let base = Material.marble(color=Color("blue1"), vein=Color("blue5"), contrast=0.75)
mut stops = 0

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Color correction</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.color_correction(exposure=stops, hue=40deg * stops)]}/>
    </Box>
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Duotone</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.duotone(shadow=Color("dark5"), highlight=Color("orange2"))]}/>
    </Box>
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Posterize</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.posterize(levels=5)]}/>
    </Box>
</Box>

animate(stops, to=1.1, duration=1.5s, ease="smootherstep")
animate(stops, to=0, duration=1.5s, ease="smootherstep")
```

| エフェクト | パラメータ |
| --- | --- |
| `Effect.color_correction(...)` | `exposure`（段数、既定値 `0`）、`gamma`（`1`）、`temperature`、`tint`、`brightness`、`contrast`、`hue`（`Angle`、`0deg`）、`saturation`（`1`）、`value`（`1`）。 |
| `Effect.invert(amount=1)` | 反転した RGB チャンネルへ向かってブレンドします（`0..1`）。 |
| `Effect.posterize(levels=6)` | カラーチャンネルを離散的な段階（バンド）へ量子化します。 |
| `Effect.duotone(shadow, highlight)` | 輝度を 2 つの `Color` 端点の間へマッピングします。 |
| `Effect.threshold(threshold=0.5, low, high)` | 輝度のしきい値でピクセルを `low` と `high` の 2 色に分割します。 |
| `Effect.channel_mixer(red, green, blue)` | 3 要素の重みリスト `[r, g, b]` から RGB 出力チャンネルを再マッピングします。 |
