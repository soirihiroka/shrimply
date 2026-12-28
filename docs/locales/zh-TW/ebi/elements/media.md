# 圖片與影片

使用 `<Image>` 可顯示點陣圖、SVG、程序式[紋理](../graphics/textures.md)或 [2D 像素著色器](../graphics/shaders.md#2d-pixel-shaders)，使用 `<Video>` 可在場景中疊加影片片段，使用 `<QrCode>` 則可算繪可掃描的 ISO/IEC 18004 QR Code。三者皆支援圓角裁切、`fit` 模式以及逐圖層 [GPU 像素 `Effect`](../graphics/materials-and-effects.md#gpu-pixel-effects)。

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

[來自 MDN 的花朵影片片段](https://github.com/mdn/shared-assets/tree/main/videos)與[由 Роман Рябенко 製作的熊蜂影片片段（CC0）](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm)。

## 圖片

將 `Texture`、`ShaderTexture(...)`、相對於 `.ebi` 檔案的路徑或 HTTPS URL 傳入 `src`。`<Image>` 接受所有[由 `Texture` 解碼的點陣圖格式](../graphics/textures.md#creating-and-loading-textures)，以及 SVG 檔案和 URL。

- 僅設定 `width` 或 `height` 即可保留長寬比，或同時設定兩者並搭配 `fit="cover"` 進行置中裁切。
- 圓角設定（`radius`、`rounded-lg`、`rounded-full`）會一併裁切紋理、點陣圖與 SVG。

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

### 為 SVG 的部分內容加上動畫

針對可繪製的 SVG 元件或群組 `id`（不含 `#`），使用 `part="needle"` 僅算繪該子樹，並使用 `exclude="needle"` 算繪其餘所有內容。兩個圖層都會保留 SVG 的 viewBox、上層變換、遮罩與裁切，並繞著圖片框架的中心旋轉（如同這個[刻度盤 SVG](../../img/ebi-dial.svg)）：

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

每個 `<Image>` 在主繪製樹中最多只能選取一個唯一的 `id`（位於 `<defs>` 內的 ID，或缺失／重複的 ID 會在準備階段失敗）。

## 影片

`<Video>` 圖層會在掛載至時間軸時開始播放：

- `offset` 選擇來源媒體中的起始時間戳記。
- `rate` 縮放播放速度（`1` 為正常速度，`0.5` 為半速）。
- `loop=true` 會持續循環播放；設為 `false` 時會停留在最後一個影格。
- `<Video>` 僅算繪視覺影格；請將配樂音訊放在 Shrimply 的音訊軌道上。
- 在瀏覽器中播放遠端片段時，需要支援跳轉搜尋（seekable）、啟用 CORS 且公開 `Content-Range` 的 HTTPS URL。

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

**Inochi2D**

請將本機 `.inp` 或 `.inx` 檔案放在 Ebi 檔案旁，並使用骨架中完全相符的參數與物理節點名稱。以下範例會轉動頭部、釋放所有物理驅動器，接著重新啟動它們。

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

時間依循元素的播放時鐘，數值則使用骨架的參數範圍。一維參數請將 `y` 設為零。每條軌道會從其預設值線性內插，並維持在最後一個關鍵影格。除非設定 `physics={false}`，否則物理預設為啟用。將 `*` 替換為驅動器名稱可僅控制該驅動器，並以最後一個適用的切換為準。停用期間，驅動器會釋出其目標參數以供直接製作動畫。

算繪器支援 PNG 與 TGA 紋理、部件、合成、網格群組與簡易單擺物理，並會以輸出尺寸重新繪製變形後的網格。不支援內嵌模型動畫與 BC7 紋理。

## QR Code

使用 `<QrCode>` 可在場景中直接放置清晰、可掃描的 ISO/IEC 18004 QR Code，或使用 [`Texture.qr_code`](../graphics/textures.md#creating-and-loading-textures) 將其產生為 `Texture`，以用於合成、濾鏡或 3D 材質。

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

| `ec` | 容錯復原能力 | 典型用途 |
| --- | --- | --- |
| `"L"` | ~7% | 列印或顯示對比清晰時的最小尺寸符號。 |
| `"M"` | ~15%（預設） | 兼顧密度與容錯率的通用平衡。 |
| `"Q"` | ~25% | 對雜訊或小螢幕尺寸具較高容忍度。 |
| `"H"` | ~30% | 最高冗餘度，適合在中央疊加徽章或標誌。 |

- `quiet_zone` 設定淺色邊框寬度，單位為模組數（預設 `4`，`0` 為無邊框）。
- `dark` 與 `light` 接受任意 `Color`（在 XML 標籤中也支援色彩字串簡寫，例如 `dark="blue5"` 與 `light="transparent"`）。
- `module_size` 設定每個方形模組的像素大小（預設 `1`，透過最近鄰取樣即可清晰縮放）。
- 省略 `version`（`1..40`）與 `mask`（`0..7`）會自動選用最小尺寸與最佳遮罩；傳入 `boost_ec=true`（或在標籤中直接寫 `boost_ec`）會在仍容納於所選版本時自動提升錯誤更正等級。
- `fit` 預設為 `"contain"`，讓模組在非正方形邊界內仍維持正方形。
- 所有 QR 選項皆接受反應式訊號，並共用 `Texture.qr_code` 快取。
