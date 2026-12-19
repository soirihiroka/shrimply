# Изображение и видео

Используйте `<Image>` для отображения растровых изображений, SVG, процедурных [текстур](../graphics/textures.md) или [2D-пиксельных шейдеров](../graphics/shaders.md#2d-pixel-shaders), а `<Video>` — для добавления видеоклипов слоями в сцену. Оба элемента поддерживают скруглённую обрезку, режимы `fit` и послойные [пиксельные GPU-эффекты `Effect`](../graphics/materials-and-effects.md#gpu-pixel-effects).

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

[Клип с цветком от MDN](https://github.com/mdn/shared-assets/tree/main/videos) и [клип со шмелём от Романа Рябенко, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## Изображение

Передайте в `src` объект `Texture`, `ShaderTexture(...)`, путь относительно файла `.ebi` или HTTPS-URL. `<Image>` принимает все [растровые форматы, декодируемые `Texture`](../graphics/textures.md#creating-and-loading-textures), а также файлы и URL в формате SVG.

- Задайте `width` или `height`, чтобы сохранить пропорции, либо задайте оба параметра с `fit="cover"` для центрированного кадрирования.
- Скругление углов (`radius`, `rounded-lg`, `rounded-full`) одинаково обрезает текстуры, растровые изображения и SVG.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

### Анимация части SVG

Укажите `id` отображаемого элемента или группы SVG (без `#`) с помощью `part="needle"`, чтобы отрендерить только это поддерево, и `exclude="needle"`, чтобы отрендерить всё остальное. Оба слоя сохраняют viewBox документа SVG, преобразования предков, маски и области обрезки и вращаются вокруг центра рамки изображения (как в этом [SVG циферблата](../../img/ebi-dial.svg)):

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

Каждый `<Image>` выбирает не более одного уникального `id` в основном дереве отрисовки (идентификаторы внутри `<defs>`, а также отсутствующие или дублирующиеся ID вызывают ошибку на этапе подготовки).

## Видео

Слой `<Video>` начинает воспроизведение в момент появления на таймлайне:

- `offset` выбирает начальную временную метку в исходном медиафайле.
- `rate` масштабирует скорость воспроизведения (`1` — обычная скорость, `0.5` — половинная).
- `loop=true` непрерывно зацикливает воспроизведение; при `false` последний кадр удерживается на экране.
- `<Video>` рендерит только видеокадры; звуковую дорожку размещайте на аудиотреке в Shrimply.
- Для удалённых клипов в браузере требуется HTTPS-URL с поддержкой перемотки (seekable), включённым CORS и открытым заголовком `Content-Range`.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```
