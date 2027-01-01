# Obraz i wideo

Użyj `<Image>`, aby wyświetlać bitmapy, pliki SVG, proceduralne [tekstury](../graphics/textures.md) lub [shadery pikseli 2D](../graphics/shaders.md#2d-pixel-shaders), `<Video>`, aby nakładać klipy wideo jako warstwy w scenie, oraz `<QrCode>`, aby renderować skanowalne kody QR ISO/IEC 18004. Wszystkie trzy elementy obsługują zaokrąglone przycinanie, tryby `fit` oraz per-warstwowe [efekty pikselowe GPU `Effect`](../graphics/materials-and-effects.md#gpu-pixel-effects).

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

**Inochi2D**

Umieść lokalny plik `.inp` lub `.inx` obok pliku Ebi. Użyj dokładnych nazw parametrów i węzłów fizyki ze swojego rigu. Poniższy przykład obraca głowę, zwalnia wszystkie sterowniki fizyki, a następnie je restartuje.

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

Czasy podążają za zegarem odtwarzania elementu. Wartości korzystają z zakresów parametrów rigu. Ustaw `y` na zero dla parametru jednowymiarowego. Każda ścieżka interpoluje liniowo od swojej wartości domyślnej i utrzymuje ostatnią klatkę kluczową. Fizyka jest domyślnie włączona, chyba że ustawisz `physics={false}`. Zastąp `*` nazwą sterownika, aby sterować wyłącznie tym sterownikiem. Wygrywa ostatni obowiązujący przełącznik. Gdy sterownik jest wyłączony, jego parametr docelowy pozostaje dostępny do bezpośredniej animacji.

Renderer obsługuje tekstury PNG i TGA, części, kompozyty, grupy siatek oraz prostą fizykę wahadła. Przerysowuje zdeformowaną siatkę w rozmiarze wyjściowym. Wbudowane animacje modeli i tekstury BC7 nie są obsługiwane.

## Kod QR

Użyj `<QrCode>`, aby umieścić ostry, skanowalny kod QR ISO/IEC 18004 bezpośrednio w scenie, lub [`Texture.qr_code`](../graphics/textures.md#creating-and-loading-textures), aby wygenerować go jako obiekt `Texture` do kompozytowania, filtrowania albo materiałów 3D.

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

| `ec` | Zdolność odzyskiwania | Typowe zastosowanie |
| --- | --- | --- |
| `"L"` | ~7% | Najmniejszy symbol przy wyraźnym kontraście wydruku lub ekranu. |
| `"M"` | ~15% (domyślny) | Uniwersalny balans między gęstością a odpornością. |
| `"Q"` | ~25% | Wyższa tolerancja na szum lub małe rozmiary ekranu. |
| `"H"` | ~30% | Maksymalna redundancja, przydatna przy nakładaniu plakietki lub logo na środku. |

- `quiet_zone` określa szerokość jasnego marginesu w modułach (domyślnie `4`, `0` oznacza brak marginesu).
- `dark` i `light` akceptują dowolny obiekt `Color` (lub skrócony zapis nazwy koloru w znacznikach XML, np. `dark="blue5"` i `light="transparent"`).
- `module_size` ustawia rozmiar w pikselach każdego kwadratowego modułu (domyślnie `1`, skalowany ostro z próbkowaniem najbliższego sąsiada).
- Pomiń `version` (`1..40`) i `mask` (`0..7`), aby automatycznie dobrać minimalny rozmiar i optymalną maskę; przekaż `boost_ec=true` (lub samo `boost_ec` w znacznikach), aby automatycznie podnieść poziom korekcji błędów, jeśli nadal mieści się w wybranej wersji.
- `fit` domyślnie przyjmuje wartość `"contain"`, dzięki czemu moduły pozostają kwadratowe w niekwadratowych granicach.
- Wszystkie opcje kodu QR akceptują reaktywne sygnały i współdzielą pamięć podręczną `Texture.qr_code`.
