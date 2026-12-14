# 画像とビデオ

ビットマップ、SVG、またはプロシージャルな[テクスチャ](../types/textures.md)を表示するには `<Image>` を、シーン内でビデオクリップをレイヤー化するには `<Video>` を使用します。どちらも角丸クリッピング、`fit` モード、およびレイヤーごとのGPU `Effect` をサポートしています。

```ebi-demo-open
let flowers = "https://cdn.jsdelivr.net/gh/mdn/shared-assets@bce59dcddb61940e27bb690b1298b1b311a4a7cf/videos/flower.mp4"
let insect = "https://upload.wikimedia.org/wikipedia/commons/0/04/Bumblebee_on_flowers.webm"
let speed: Number<0.25, 3, 0.05> = reflect(1, label="Playback speed")
mut intro = 0.0
mut split = 0.0
mut expand = 0.0
mut outro = 0.0

fn monochrome(amount: Number, red: Number, green: Number, blue: Number): List<Effect> {
    let luma = [0.2126, 0.7152, 0.0722] * amount
    let color = 1.0 - amount
    return amount == 0.0 ? [] : [Effect.channel_mixer(red=[color, 0, 0] + red * luma,
        green=[0, color, 0] + green * luma, blue=[0, 0, color] + blue * luma)]
}

let left = <Video src={flowers} width={100% - 52% * split} height={100% - 18% * split}
    position={[-25% * split, 0%]} radius={18pt * split} opacity={intro * (1.0 - expand)}
    effects={monochrome(split, 0.98, 0.67, 0.36)} fit="cover" offset={500ms} rate={speed} loop={true}/>
let right = <Video src={insect} width={48% + 52% * expand} height={82% + 18% * expand}
    position={[(76% - 51% * split) * (1.0 - expand), 0%]} radius={18pt * (1.0 - expand)} opacity={1.0 - outro}
    effects={monochrome(1.0 - expand, 0.35, 0.85, 0.98)} fit="cover" rate={speed} loop={true}/>

left
animate(intro, to=1.0, duration=650ms, ease="smootherstep")
wait(450ms)
right
animate(split, to=1.0, duration=1.2s, ease="spring")
wait(900ms)
animate(expand, to=1.0, duration=1.3s, ease="spring")
wait(700ms)
animate(outro, to=1.0, duration=650ms, ease="smootherstep")
wait(300ms)
```

[MDNの花のクリップ](https://github.com/mdn/shared-assets/tree/main/videos)および[Роман Рябенкоによるマルハナバチのクリップ（CC0）](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm)。

## 画像

`src` には `Texture`、ローカル画像のパス、またはHTTPS URLを渡します。`<Image>` は SVGパスおよびURLに加え、[`Texture` でデコードされるすべてのビットマップ形式](../types/textures.md#creating-and-loading-textures)をサポートしています。

- アスペクト比を維持するには片方の寸法（`width` または `height`）だけを設定します。中央で切り抜く場合は両方を設定して `fit="cover"` を指定します。
- 角丸（`radius`、`rounded-lg`、`rounded-full`）は、テクスチャやSVGを含め、画像そのものをクリッピングします。

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

表示前にピクセルを直接処理するには、[テクスチャ](../types/textures.md)を読み込むか作成するか、あるいは[GPU関数](../functions.md#gpu-functions)でプロシージャルテクスチャをレンダリングしてください。

## ビデオ

`<Video>` クリップは、そのレイヤーが表示されると再生を開始します。

- `offset` はソース内の開始タイムスタンプを選択します。
- `rate` は再生速度の倍率を指定します（`1` が通常速度、`0.5` が半分の速度です）。
- `loop=true` を指定するとクリップが繰り返されます。ループがオフの場合、レイヤーの残りの時間は最後のフレームが保持されます。
- `Video` はビデオフレームのみをレンダリングします。オーディオはShrimplyで別途追加してください。
- ローカルクリップには `.ebi` ファイルからの相対パスを使用します。ブラウザーでリモートクリップを使用するには、CORSが有効で `Content-Range` が公開された、シーク可能なHTTPS URLが必要です。

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

## GPUエフェクト

`effects` は、`Image`、`Video`、または `Material` を備えた `Box` をレンダリングした後、GPUピクセルエフェクトのリストを順番に実行します。深度順序を保持するには、[`Scene3D`](scene-3d.md) レイヤー全体にピクセルエフェクトを適用してください。

```ebi
mut exposure = 0
<Image src={texture} width={60%}
    effects={[Effect.color_correction(exposure=exposure, saturation=0.8), Effect.posterize(levels=12)]}/>
animate(exposure, to=1, duration=1.4s, ease="smootherstep")
```

利用可能なエフェクトには、`Effect.color_correction`（ストップ単位の `exposure`、角度としての `hue`、デフォルトが `1` の `gamma`/`saturation`/`value`）、`invert`、`posterize`、`duotone`、`threshold`、`channel_mixer` があります。
