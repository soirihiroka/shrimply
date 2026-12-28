# 图像与视频

使用 `<Image>` 显示位图、SVG、程序化[纹理](../graphics/textures.md)或 [2D 像素着色器](../graphics/shaders.md#2d-pixel-shaders)，使用 `<Video>` 在场景中叠加视频片段，使用 `<QrCode>` 渲染可扫描的 ISO/IEC 18004 二维码。三者均支持圆角裁剪、`fit` 适应模式以及逐图层 [GPU 像素 `Effect`](../graphics/materials-and-effects.md#gpu-pixel-effects)。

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

向 `src` 传入 `Texture`、`ShaderTexture(...)`、相对于 `.ebi` 文件的路径或 HTTPS URL。`<Image>` 接受所有[由 `Texture` 解码的位图格式](../graphics/textures.md#creating-and-loading-textures)，同时也支持 SVG 文件和 URL。

- 仅设置 `width` 或 `height` 之一可保持纵横比；同时设置两者并搭配 `fit="cover"` 可实现居中裁剪。
- 圆角属性（`radius`、`rounded-lg`、`rounded-full`）会同样裁剪纹理、位图和 SVG。

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

### 为 SVG 的局部制作动画

针对可绘制 SVG 元素或分组的 `id`（不含 `#`），使用 `part="needle"` 仅渲染该子树，使用 `exclude="needle"` 渲染其余所有内容。两个图层都会保留 SVG 的 viewBox、祖先变换、遮罩与裁剪，并围绕图像框中心旋转（如此处的[表盘 SVG](../../img/ebi-dial.svg) 所示）：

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

每个 `<Image>` 最多只能在主绘制树中选择一个唯一的 `id`（位于 `<defs>` 中的 ID，或缺失/重复的 ID 都会在准备阶段报错）。

## 视频

`<Video>` 图层挂载到时间线上时即开始播放：

- `offset` 选择源媒体中的起始时间戳。
- `rate` 缩放播放速度（`1` 为正常速度，`0.5` 为半速）。
- `loop=true` 持续循环播放；设为 `false` 时定格在最后一帧。
- `<Video>` 仅渲染画面帧；请将配乐音频放在 Shrimply 的音频轨道上。
- 浏览器中的远程片段需要支持跳转（seekable）、已启用 CORS 且暴露 `Content-Range` 的 HTTPS URL。

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

**Inochi2D**

将本地 `.inp` 或 `.inx` 文件放在 Ebi 文件旁，并使用绑定中确切的参数名和物理节点名。以下示例会转动头部、释放所有物理驱动器，然后再重新启动它们。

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

时间遵循元素的播放时钟，数值使用绑定的参数范围。对于一维参数，请将 `y` 设为 0。每条轨道从默认值线性插值，并保持最后一个关键帧的值。除非设置 `physics={false}`，否则物理效果默认启用。将 `*` 替换为驱动器名称即可单独控制该驱动器，最后生效的开关优先。禁用期间，驱动器的目标参数可直接用于动画制作。

渲染器支持 PNG 和 TGA 纹理、部件、合成、网格组和简单摆锤物理，并按输出尺寸重绘变形网格。不支持内置模型动画和 BC7 纹理。

## 二维码

使用 `<QrCode>` 可在场景中直接放置清晰、可扫描的 ISO/IEC 18004 二维码，或使用 [`Texture.qr_code`](../graphics/textures.md#creating-and-loading-textures) 将其生成为 `Texture`，用于合成、滤镜或 3D 材质。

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

| `ec` | 纠错恢复能力 | 典型用途 |
| --- | --- | --- |
| `"L"` | ~7% | 打印或屏幕对比度清晰时的最小尺寸符号。 |
| `"M"` | ~15%（默认） | 兼顾密度与容错率的通用配置。 |
| `"Q"` | ~25% | 对噪点或小屏幕尺寸有更高的容忍度。 |
| `"H"` | ~30% | 最高冗余度，适合在中央叠加徽章或标志。 |

- `quiet_zone` 设置浅色边框宽度，单位为模块数（默认 `4`，设为 `0` 则无边框）。
- `dark` 和 `light` 接受任意 `Color`（在 XML 标签中也支持颜色字符串简写，如 `dark="blue5"` 和 `light="transparent"`）。
- `module_size` 设置每个方形模块的像素尺寸（默认 `1`，通过最近邻采样可清晰缩放）。
- 省略 `version`（`1..40`）和 `mask`（`0..7`）将自动选择最小尺寸与最佳掩码；传入 `boost_ec=true`（或在标签中直接写 `boost_ec`）会在仍适配所选版本的前提下自动提升纠错等级。
- `fit` 默认为 `"contain"`，确保模块在非正方形边界内仍保持正方形。
- 所有二维码选项均支持响应式信号，并共享 `Texture.qr_code` 缓存。
