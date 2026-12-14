# 图像与视频

使用 `<Image>` 显示位图、SVG 或程序化生成的[纹理](../types/textures.md)，使用 `<Video>` 在场景中叠加视频片段。两者均支持圆角裁剪、`fit` 适应模式以及逐层 GPU `Effect`。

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

[来自 MDN 的花朵片段](https://github.com/mdn/shared-assets/tree/main/videos)以及[由 Роман Рябенко 提供的熊蜂片段，CC0 协议](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm)。

## 图像

向 `src` 传入 `Texture`、本地图像路径或 HTTPS URL。`<Image>` 支持所有[由 `Texture` 解码的位图格式](../types/textures.md#creating-and-loading-textures)，同时也支持 SVG 路径和 URL。

- 仅设置一个尺寸属性（`width` 或 `height`）可保持纵横比；同时设置两个尺寸并搭配 `fit="cover"` 可实现居中裁剪。
- 圆角属性（`radius`、`rounded-lg`、`rounded-full`）会直接裁剪图像本身，包括纹理和 SVG。

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

若要在显示前直接处理像素，请加载或创建 [Texture](../types/textures.md)，或使用 [GPU 函数](../functions.md#gpu-functions)渲染程序化纹理。

## 视频

`<Video>` 片段会在其所在图层出现时开始播放。

- `offset` 用于选择源视频中的起始时间戳。
- `rate` 用于缩放播放速度（`1` 为正常速度，`0.5` 为半速）。
- `loop=true` 可循环播放片段；关闭循环时，图层剩余时间内将定格在最后一帧。
- `Video` 仅渲染视频画面——请在 Shrimply 中单独添加音频。
- 本地片段请使用相对于 `.ebi` 文件的路径。浏览器中的远程片段需要支持跳转（seekable）的 HTTPS URL，且已启用 CORS 并暴露 `Content-Range` 响应头。

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

## GPU 效果

`effects` 会在渲染 `Image`、`Video` 或带有 `Material` 的 `Box` 之后，按顺序运行一组 GPU 像素效果。请将像素效果应用于整个 [`Scene3D`](scene-3d.md) 图层，以保留深度排序。

```ebi
mut exposure = 0
<Image src={texture} width={60%}
    effects={[Effect.color_correction(exposure=exposure, saturation=0.8), Effect.posterize(levels=12)]}/>
animate(exposure, to=1, duration=1.4s, ease="smootherstep")
```

可用效果包括 `Effect.color_correction`（`exposure` 以档位为单位、`hue` 为角度、`gamma`/`saturation`/`value` 默认值为 `1`）、`invert`、`posterize`、`duotone`、`threshold` 以及 `channel_mixer`。
