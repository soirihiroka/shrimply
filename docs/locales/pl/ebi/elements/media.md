# Obraz i wideo

Użyj `<Image>`, aby wyświetlać bitmapy, pliki SVG lub proceduralne [tekstury](../types/textures.md), oraz `<Video>`, aby nakładać klipy wideo w scenie. Oba elementy obsługują zaokrąglone przycinanie, tryby `fit` oraz przypisane do warstwy efekty GPU `Effect`.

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

[Klip z kwiatem z MDN](https://github.com/mdn/shared-assets/tree/main/videos) oraz [klip z trzmielem (Роман Рябенко, CC0)](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## Obraz

Przekaż `Texture`, lokalną ścieżkę do obrazu lub adres URL HTTPS do parametru `src`. `<Image>` obsługuje wszystkie [formaty bitmap dekodowane przez `Texture`](../types/textures.md#creating-and-loading-textures), a także ścieżki i adresy URL plików SVG.

- Ustaw jeden wymiar (`width` lub `height`), aby zachować proporcje obrazu, lub ustaw oba wraz z `fit="cover"`, aby wyśrodkować kadrowanie.
- Zaokrąglenie (`radius`, `rounded-lg`, `rounded-full`) przycina sam obraz, w tym tekstury i pliki SVG.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

Aby przetwarzać piksele bezpośrednio przed wyświetleniem, wczytaj lub utwórz obiekt [Texture](../types/textures.md) albo wyrenderuj proceduralne tekstury za pomocą [funkcji GPU](../functions.md#gpu-functions).

## Wideo

Klip `<Video>` rozpoczyna odtwarzanie w momencie pojawienia się jego warstwy.

- `offset` wybiera początkowy znacznik czasu w pliku źródłowym.
- `rate` skaluje szybkość odtwarzania (`1` to normalna prędkość, `0.5` to połowa prędkości).
- `loop=true` zapętla klip; gdy zapętlenie jest wyłączone, ostatnia klatka zostaje zatrzymana na pozostały czas trwania warstwy.
- `Video` renderuje wyłącznie klatki wideo — dźwięk dodaj osobno w Shrimply.
- Dla lokalnych klipów użyj ścieżki względnej względem pliku `.ebi`. Zdalne klipy w przeglądarce wymagają adresu URL HTTPS obsługującego przewijanie, z włączonym CORS i udostępnionym nagłówkiem `Content-Range`.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

## Efekty GPU

Właściwość `effects` uruchamia kolejno listę efektów pikselowych GPU po wyrenderowaniu elementu `Image`, `Video` lub `Box` z przypisanym `Material`. Zastosuj efekty pikselowe do całej warstwy [`Scene3D`](scene-3d.md), aby zachować kolejność głębi.

```ebi
mut exposure = 0
<Image src={texture} width={60%}
    effects={[Effect.color_correction(exposure=exposure, saturation=0.8), Effect.posterize(levels=12)]}/>
animate(exposure, to=1, duration=1.4s, ease="smootherstep")
```

Dostępne efekty obejmują `Effect.color_correction` (`exposure` w stopniach EV, `hue` jako kąt, `gamma`/`saturation`/`value` z domyślną wartością `1`), `invert`, `posterize`, `duotone`, `threshold` oraz `channel_mixer`.
