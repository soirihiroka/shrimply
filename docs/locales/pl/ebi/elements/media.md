# Obraz i wideo

Użyj `<Image>`, aby wyświetlać bitmapy, pliki SVG, proceduralne [tekstury](../graphics/textures.md) lub [shadery pikseli 2D](../graphics/shaders.md#2d-pixel-shaders), oraz `<Video>`, aby nakładać klipy wideo jako warstwy w scenie. Oba elementy obsługują zaokrąglone przycinanie, tryby `fit` oraz per-warstwowe [efekty pikselowe GPU `Effect`](../graphics/materials-and-effects.md#gpu-pixel-effects).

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

[Klip z kwiatem z MDN](https://github.com/mdn/shared-assets/tree/main/videos) oraz [klip z trzmielem autorstwa Роман Рябенко, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## Obraz

Przekaż do `src` obiekt `Texture`, `ShaderTexture(...)`, ścieżkę względną wobec pliku `.ebi` lub adres HTTPS. `<Image>` akceptuje wszystkie [formaty bitmap dekodowane przez `Texture`](../graphics/textures.md#creating-and-loading-textures) oraz pliki i adresy URL SVG.

- Ustaw `width` albo `height`, aby zachować proporcje, lub ustaw oba wymiary wraz z `fit="cover"` dla wyśrodkowanego kadrowania.
- Zaokrąglanie narożników (`radius`, `rounded-lg`, `rounded-full`) jednakowo przycina tekstury, bitmapy i pliki SVG.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

### Animowanie części pliku SVG

Wskaż `id` rysowalnego elementu lub grupy SVG (bez `#`), używając `part="needle"`, aby wyrenderować wyłącznie to poddrzewo, oraz `exclude="needle"`, aby wyrenderować wszystko pozostałe. Obie warstwy zachowują viewBox dokumentu SVG, transformacje przodków, maski oraz przycinania i obracają się wokół środka ramki obrazu (jak w tym [pliku SVG tarczy](../../img/ebi-dial.svg)):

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

Każdy element `<Image>` wybiera co najwyżej jedno unikalne `id` w głównym drzewie rysowania (identyfikatory wewnątrz `<defs>` oraz brakujące lub zduplikowane identyfikatory powodują błąd na etapie przygotowania).

## Wideo

Warstwa `<Video>` rozpoczyna odtwarzanie w momencie zamontowania na osi czasu:

- `offset` wybiera początkowy znacznik czasu w materiale źródłowym.
- `rate` skaluje prędkość odtwarzania (`1` to normalna prędkość, `0.5` to połowa prędkości).
- `loop=true` zapętla odtwarzanie w nieskończoność; przy `false` ostatnia klatka zostaje zatrzymana.
- `<Video>` renderuje wyłącznie klatki obrazu; ścieżkę dźwiękową umieść na ścieżce audio w Shrimply.
- Zdalne klipy w przeglądarce wymagają adresu HTTPS obsługującego przewijanie (seekable) z włączonym CORS i udostępnionym nagłówkiem `Content-Range`.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```
