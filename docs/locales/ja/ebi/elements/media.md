# 画像とビデオ

ビットマップ、SVG、プロシージャルな[テクスチャ](../graphics/textures.md)、または [2D ピクセルシェーダー](../graphics/shaders.md#2d-pixel-shaders)を表示するには `<Image>` を、シーン内にビデオクリップをレイヤー配置するには `<Video>` を、スキャン可能な ISO/IEC 18004 QR コードを描画するには `<QrCode>` を使用します。いずれも角丸クリッピング、`fit` モード、およびレイヤーごとの [GPU ピクセル `Effect`](../graphics/materials-and-effects.md#gpu-pixel-effects) に対応しています。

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

[MDN の花のクリップ](https://github.com/mdn/shared-assets/tree/main/videos)および[Роман Рябенко によるマルハナバチのクリップ（CC0）](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm)。

## 画像

`src` には `Texture`、`ShaderTexture(...)`、`.ebi` ファイルからの相対パス、または HTTPS URL を渡します。`<Image>` は [`Texture` がデコードできるすべてのビットマップ形式](../graphics/textures.md#creating-and-loading-textures)に加えて SVG ファイルおよび URL に対応しています。

- `width` または `height` のどちらか一方を指定すると縦横比が維持され、両方を指定して `fit="cover"` を使うと中央基準でトリミングされます。
- 角丸指定（`radius`、`rounded-lg`、`rounded-full`）はテクスチャ、ビットマップ、SVG のいずれにも同様にクリッピングを適用します。

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

### SVG の一部をアニメーションする

描画可能な SVG 要素またはグループの `id`（`#` なし）を対象にし、`part="needle"` でそのサブツリーのみを描画し、`exclude="needle"` でそれ以外を描画します。両方のレイヤーは SVG の viewBox、祖先要素の変換、マスク、クリップを保持し、画像フレームの中心を軸に回転します（この[ダイヤル SVG](../../img/ebi-dial.svg)の例を参照）：

```ebi-demo-open
let dial = "https://raw.githubusercontent.com/soirihiroka/shrimply/main/docs/source/img/ebi-dial.svg"
let hand = <Image src={dial} part="needle" width={180pt} rotation={-125deg}
    x_align={Align.Center} y_align={Align.Center}/>
<Image src={dial} exclude="needle" width={180pt} x_align={Align.Center} y_align={Align.Center}/>
hand.rotate_to(95deg, duration=1.6s, ease="smootherstep")
hand.rotate_to(35deg, duration=900ms)
wait(400ms)
hand.rotate_to(-125deg, duration=900ms, ease="smootherstep")
```

各 `<Image>` が選択できるのは、メインの描画ツリー内にある一意な `id` 最大 1 つまでです（`<defs>` 内の ID や、存在しない・重複する ID は準備段階でエラーになります）。

## ビデオ

`<Video>` レイヤーはタイムライン上にマウントされると再生を開始します。

- `offset` はソースメディア内の再生開始タイムスタンプを指定します。
- `rate` は再生速度を倍率で指定します（`1` が通常速度、`0.5` が半分の速度）。
- `loop=true` は連続再生を繰り返し、`false` の場合は最終フレームが保持されます。
- `<Video>` は映像フレームのみを描画します。サウンドトラック音声は Shrimply のオーディオトラックに配置してください。
- ブラウザーでリモートクリップを再生するには、CORS が有効で `Content-Range` が公開されたシーク可能な HTTPS URL が必要です。

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

**Inochi2D**

Ebi ファイルの隣にローカルの `.inp` または `.inx` ファイルを配置し、リグの正確なパラメーター名と物理ノード名を指定します。次の例では頭を回転させ、すべての物理ドライバーを解放したあと再開します。

```ebi
let avatar = <Inochi2D src="Aka.inx" width={480pt} height={480pt}
    keys={[
        {at: 0s, name: "Head:: Yaw-Pitch", x: -0.7, y: 0},
        {at: 1s, name: "Head:: Yaw-Pitch", x: 0.7, y: 0}
    ]}
    switches={[
        {at: 800ms, node: "*", enabled: false},
        {at: 1500ms, node: "*", enabled: true}
    ]} />
Animation(children=[avatar])
wait(2s)
```

時刻は要素の再生クロックに従い、値にはリグのパラメーター範囲を使用します。1 次元パラメーターでは `y` を 0 に設定してください。各トラックはデフォルト値から線形補間され、最後のキーの値を保持します。物理演算は `physics={false}` を指定しない限り有効で開始します。特定のドライバーだけを制御するには、`*` をドライバー名に置き換えてください。最後に該当した切り替えが優先され、無効化されている間は対象パラメーターを直接アニメーション化できます。

レンダラーは PNG および TGA テクスチャ、パーツ、コンポジット、メッシュグループ、および単純な振り子物理に対応しています。変形後のメッシュは出力サイズで再描画されます。モデル埋め込みアニメーションと BC7 テクスチャは非対応です。

## QR コード

シーン内に鮮明でスキャン可能な ISO/IEC 18004 QR コードを直接配置するには `<QrCode>` を、合成・フィルター・3D マテリアル向けの `Texture` として生成するには [`Texture.qr_code`](../graphics/textures.md#creating-and-loading-textures) を使用します。

```ebi-demo-open
mut hue = 220deg
sig accent = Oklch(0.32, 0.14, hue)
let qr = <QrCode data="https://shrimply.dev" ec="H" dark={accent} light="light1"
    width={148pt} rounded-lg x_align={Align.Center} y_align={Align.Center}/>

qr
animate(hue, to=340deg, duration=1.8s, ease="smootherstep")
animate(hue, to=220deg, duration=1.8s, ease="smootherstep")
```

```ebi-signature
QrCode(
    data: String,
    ec: "L" | "M" | "Q" | "H" = "M",
    quiet_zone: Number = 4,
    dark: Color = Color("#000000"),
    light: Color = Color("#ffffff"),
    module_size: Number = 1,
    version?: Number,
    mask?: Number,
    boost_ec: Bool = false,
    fit: "contain" | "fill" | "cover" = "contain"
): Element
```

| `ec` | 復元能力 | 主な用途 |
| --- | --- | --- |
| `"L"` | 約 7% | 印刷や画面のコントラストが鮮明な場合の最小シンボル。 |
| `"M"` | 約 15%（デフォルト） | 密度と耐性のバランスに優れた汎用設定。 |
| `"Q"` | 約 25% | ノイズが多い環境や小さい画面サイズ向けの高い耐性。 |
| `"H"` | 約 30% | 最大の冗長性。中央にバッジやロゴを重ねる場合に有用。 |

- `quiet_zone` は周囲の明るい余白幅をモジュール単位で指定します（デフォルト `4`、`0` で余白なし）。
- `dark` と `light` は任意の `Color` を受け付けます（XML タグ内では `dark="blue5"` や `light="transparent"` のような色文字列の省略記法も使用できます）。
- `module_size` は各正方形モジュールのピクセルサイズを指定します（デフォルト `1`、最近傍サンプリングで鮮明に拡大縮小されます）。
- `version`（`1..40`）と `mask`（`0..7`）を省略すると、最小バージョンと最適なマスクが自動選択されます。`boost_ec=true`（XML タグでは値なしの `boost_ec`）を渡すと、選択されたバージョンに収まる範囲で誤り訂正レベルが自動的に引き上げられます。
- `fit` のデフォルトは `"contain"` で、非正方形の領域内でもモジュールが正方形に保たれます。
- すべての QR オプションはリアクティブなシグナルを受け付け、`Texture.qr_code` のキャッシュを共有します。
