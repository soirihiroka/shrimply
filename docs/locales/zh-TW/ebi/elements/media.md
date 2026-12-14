# 圖片與影片

使用 `<Image>` 可顯示點陣圖、SVG 或程序式[紋理](../types/textures.md)，使用 `<Video>` 則可在場景中疊加影片片段。兩者皆支援圓角裁切、`fit` 模式以及逐圖層的 GPU `Effect`。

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

將 `Texture`、本機圖片路徑或 HTTPS URL 傳入 `src`。`<Image>` 支援所有[由 `Texture` 解碼的點陣圖格式](../types/textures.md#creating-and-loading-textures)，以及 SVG 路徑和 URL。

- 僅設定單一維度（`width` 或 `height`）即可保留長寬比，或同時設定兩者並搭配 `fit="cover"` 進行置中裁切。
- 圓角設定（`radius`、`rounded-lg`、`rounded-full`）會直接裁切圖片本身，包含紋理與 SVG。

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

若要在顯示前直接處理像素，請載入或建立 [Texture](../types/textures.md)，或使用 [GPU 函式](../functions.md#gpu-functions)算繪程序式紋理。

## 影片

`<Video>` 片段會在所屬圖層出現時開始播放。

- `offset` 用於選取來源中的起始時間戳記。
- `rate` 用於縮放播放速度（`1` 為正常速度，`0.5` 為半速）。
- `loop=true` 會重複播放片段；若關閉循環，最後一個影格會在圖層剩餘時間內保持顯示。
- `Video` 僅會算繪視訊影格——請在 Shrimply 中另外加入音訊。
- 本機片段請使用相對於 `.ebi` 檔案的路徑。在瀏覽器中播放遠端片段時，需要支援搜尋、啟用 CORS 且公開 `Content-Range` 的 HTTPS URL。

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

## GPU 特效

`effects` 會在算繪 `Image`、`Video` 或由 `Material` 支援的 `Box` 之後，依序執行一組 GPU 像素特效。請將像素特效套用至整個 [`Scene3D`](scene-3d.md) 圖層，以保留深度順序。

```ebi
mut exposure = 0
<Image src={texture} width={60%}
    effects={[Effect.color_correction(exposure=exposure, saturation=0.8), Effect.posterize(levels=12)]}/>
animate(exposure, to=1, duration=1.4s, ease="smootherstep")
```

可用的特效包含 `Effect.color_correction`（`exposure` 以檔位為單位，`hue` 為角度，`gamma`/`saturation`/`value` 預設為 `1`）、`invert`、`posterize`、`duotone`、`threshold` 與 `channel_mixer`。
