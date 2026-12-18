# 圖片與影片

使用 `<Image>` 可顯示點陣圖、SVG、程序式[紋理](../graphics/textures.md)或 [2D 像素著色器](../graphics/shaders.md#2d-pixel-shaders)，使用 `<Video>` 則可在場景中疊加影片片段。兩者皆支援圓角裁切、`fit` 模式以及逐圖層 [GPU 像素 `Effect`](../graphics/materials-and-effects.md#gpu-pixel-effects)。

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
