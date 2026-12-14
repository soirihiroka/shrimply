# Изображение и видео

Используйте `<Image>` для отображения растровых изображений, SVG или процедурных
[текстур](../types/textures.md), а `<Video>` — для наложения видеоклипов в
сцене. Оба элемента поддерживают скруглённую обрезку, режимы `fit` и послойные GPU-эффекты `Effect`.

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

[Видеоклип с цветком из MDN](https://github.com/mdn/shared-assets/tree/main/videos) и [видеоклип со шмелём, автор Роман Рябенко, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## Изображение

Передайте `Texture`, локальный путь к изображению или HTTPS-URL в `src`. `<Image>`
поддерживает все [растровые форматы, декодируемые `Texture`](../types/textures.md#creating-and-loading-textures),
а также локальные пути и URL для SVG.

- Задайте один размер (`width` или `height`), чтобы сохранить соотношение сторон, или задайте оба
  с `fit="cover"` для центрированного кадрирования.
- Скругление (`radius`, `rounded-lg`, `rounded-full`) обрезает само изображение,
  включая текстуры и SVG.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

Чтобы обработать пиксели напрямую перед отображением, загрузите или создайте
[Texture](../types/textures.md) либо сгенерируйте процедурные текстуры с помощью
[GPU-функции](../functions.md#gpu-functions).

## Видео

Клип `<Video>` начинает воспроизводиться при появлении своего слоя.

- `offset` выбирает начальную метку времени в источнике.
- `rate` масштабирует скорость воспроизведения (`1` — обычная скорость, `0.5` — половинная скорость).
- `loop=true` повторяет клип; при отключённом зацикливании последний кадр удерживается до
  конца времени жизни слоя.
- `Video` рендерит только видеокадры — аудио добавляйте отдельно в Shrimply.
- Для локальных клипов используйте путь относительно файла `.ebi`. Для удалённых клипов в
  браузере требуется HTTPS-URL с поддержкой перемотки, включённым CORS и открытым
  заголовком `Content-Range`.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

## GPU-эффекты

`effects` применяет список пиксельных GPU-эффектов по порядку после рендеринга `Image`,
`Video` или `Box` с `Material`. Применяйте пиксельные эффекты ко всему слою
[`Scene3D`](scene-3d.md), чтобы сохранить порядок глубины.

```ebi
mut exposure = 0
<Image src={texture} width={60%}
    effects={[Effect.color_correction(exposure=exposure, saturation=0.8), Effect.posterize(levels=12)]}/>
animate(exposure, to=1, duration=1.4s, ease="smootherstep")
```

Среди доступных эффектов: `Effect.color_correction` (`exposure` в ступенях экспозиции, `hue`
как угол, `gamma`/`saturation`/`value` со значением `1` по умолчанию), `invert`,
`posterize`, `duotone`, `threshold` и `channel_mixer`.
