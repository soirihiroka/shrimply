# Bild und Video

Verwende `<Image>`, um Bitmaps, SVGs, prozedurale [Texturen](../graphics/textures.md) oder [2D-Pixel-Shader](../graphics/shaders.md#2d-pixel-shaders) anzuzeigen, `<Video>`, um Videoclips in einer Szene zu schichten, und `<QrCode>`, um scanbare QR-Codes nach ISO/IEC 18004 zu rendern. Alle drei unterstützen abgerundetes Zuschneiden, `fit`-Modi und ebenenbezogene [GPU-Pixel-`Effect`s](../graphics/materials-and-effects.md#gpu-pixel-effects).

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

[Blumen-Clip von MDN](https://github.com/mdn/shared-assets/tree/main/videos) und [Hummel-Clip von Роман Рябенко, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## Bild

Übergib eine `Texture`, `ShaderTexture(...)`, einen Pfad relativ zur `.ebi`-Datei oder eine HTTPS-URL an `src`. `<Image>` akzeptiert alle [von `Texture` dekodierten Bitmap-Formate](../graphics/textures.md#creating-and-loading-textures) sowie SVG-Dateien und -URLs.

- Gib entweder `width` oder `height` an, um das Seitenverhältnis beizubehalten, oder gib beide zusammen mit `fit="cover"` für einen zentrierten Zuschnitt an.
- Eckenabrundungen (`radius`, `rounded-lg`, `rounded-full`) beschneiden Texturen, Bitmaps und SVGs gleichermaßen.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

### Einen Teil einer SVG animieren

Sprich die `id` eines zeichnbaren SVG-Elements oder einer Gruppe (ohne `#`) mit `part="needle"` an, um nur diesen Teilbaum zu rendern, und mit `exclude="needle"`, um alles andere zu rendern. Beide Ebenen bewahren die viewBox, übergeordnete Transformationen, Masken und Schnittpfade der SVG und drehen sich um die Mitte des Bildrahmens (wie in dieser [Zifferblatt-SVG](../../img/ebi-dial.svg)):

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

Jedes `<Image>` wählt höchstens eine eindeutige `id` im Hauptzeichnungsbaum aus (IDs innerhalb von `<defs>` sowie fehlende oder doppelte IDs schlagen bei der Vorbereitung fehl).

## Video

Eine `<Video>`-Ebene beginnt mit der Wiedergabe, sobald sie auf der Zeitleiste eingebunden wird:

- `offset` wählt den Startzeitpunkt im Quellmedium aus.
- `rate` skaliert die Wiedergabegeschwindigkeit (`1` entspricht normaler Geschwindigkeit, `0.5` der halben Geschwindigkeit).
- `loop=true` wiederholt endlos; bei `false` wird das letzte Einzelbild gehalten.
- `<Video>` rendert nur visuelle Einzelbilder; platziere den Begleitton auf einer Audiospur in Shrimply.
- Entfernte Clips im Browser erfordern eine direkt ansteuerbare HTTPS-URL mit aktiviertem CORS und freigegebenem `Content-Range`.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

**Inochi2D**

Lege eine lokale `.inp`- oder `.inx`-Datei neben die Ebi-Datei. Verwende die exakten Parameter- und Physik-Knotennamen aus deinem Rig. Das folgende Beispiel dreht den Kopf, gibt alle Physik-Treiber frei und startet sie anschließend neu.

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

Zeiten folgen der Wiedergabe-Uhr des Elements. Werte nutzen die Parameterbereiche des Rigs. Setze `y` bei einem eindimensionalen Parameter auf null. Jede Spur interpoliert linear ab ihrem Standardwert und hält ihren letzten Key. Physik ist standardmäßig aktiviert, sofern du nicht `physics={false}` setzt. Ersetze `*` durch einen Treibernamen, um nur diesen Treiber zu steuern. Der letzte zutreffende Umschaltpunkt gewinnt. Solange ein Treiber deaktiviert ist, steht sein Zielparameter für direkte Animation zur Verfügung.

Der Renderer unterstützt PNG- und TGA-Texturen, Parts, Composites, Mesh-Gruppen und einfache Pendelphysik. Er zeichnet das verformte Mesh in Ausgabegröße neu. Eingebettete Modellanimationen und BC7-Texturen werden nicht unterstützt.

## QR-Code

Verwende `<QrCode>`, um einen gestochen scharfen, scanbaren QR-Code nach ISO/IEC 18004 direkt in einer Szene zu platzieren, oder [`Texture.qr_code`](../graphics/textures.md#creating-and-loading-textures), um einen als `Texture` für Compositing, Filter oder 3D-Materialien zu erzeugen.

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

| `ec` | Fehlerkorrektur | Typischer Einsatz |
| --- | --- | --- |
| `"L"` | ~7 % | Kleinstes Symbol bei sauberem Druck- oder Displaykontrast. |
| `"M"` | ~15 % (Standard) | Ausgewogenes Verhältnis aus Dichte und Robustheit für den Alltag. |
| `"Q"` | ~25 % | Höhere Toleranz gegenüber Bildrauschen oder kleinen Bildschirmgrößen. |
| `"H"` | ~30 % | Maximale Redundanz, nützlich bei einem zentralen Badge oder Logo. |

- `quiet_zone` legt die Breite des hellen Rands in Modulen fest (Standard `4`, `0` für randlos).
- `dark` und `light` akzeptieren jede `Color` (oder Kurzschreibweisen für Farbnamen wie `dark="blue5"` und `light="transparent"` in XML-Tags).
- `module_size` legt die Pixelgröße jedes quadratischen Moduls fest (Standard `1`, was mit Nearest-Neighbor-Abtastung scharf skaliert).
- Lass `version` (`1..40`) und `mask` (`0..7`) weg, um automatisch die kleinste Größe und optimale Maske zu wählen; übergib `boost_ec=true` (oder nur `boost_ec` in Tags), um die Fehlerkorrektur automatisch zu erhöhen, wenn sie noch in die gewählte Version passt.
- `fit` ist standardmäßig `"contain"`, damit Module innerhalb nicht-quadratischer Grenzen quadratisch bleiben.
- Alle QR-Optionen akzeptieren reaktive Signale und teilen sich den `Texture.qr_code`-Cache.
