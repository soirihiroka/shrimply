# Bild und Video

Verwende `<Image>`, um Bitmaps, SVGs oder prozedurale
[Texturen](../types/textures.md) anzuzeigen, und `<Video>`, um Videoclips in einer
Szene anzuordnen. Beide unterstützen abgerundetes Zuschneiden, `fit`-Modi und ebenenbezogene GPU-`Effect`s.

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

Übergib eine `Texture`, einen lokalen Bildpfad oder eine HTTPS-URL an `src`. `<Image>`
unterstützt alle [von `Texture` dekodierten Bitmap-Formate](../types/textures.md#creating-and-loading-textures)
sowie SVG-Pfade und -URLs.

- Gib eine Dimension (`width` oder `height`) an, um das Seitenverhältnis beizubehalten, oder gib beide
  zusammen mit `fit="cover"` für einen zentrierten Zuschnitt an.
- Abrundungen (`radius`, `rounded-lg`, `rounded-full`) beschneiden das Bild selbst,
  einschließlich Texturen und SVGs.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

Um Pixel direkt vor der Anzeige zu verarbeiten, lade oder erstelle eine
[Texture](../types/textures.md) oder rendere prozedurale Texturen mit einer
[GPU-Funktion](../functions.md#gpu-functions).

## Video

Ein `<Video>`-Clip beginnt mit der Wiedergabe, sobald seine Ebene erscheint.

- `offset` wählt den Startzeitpunkt in der Quelle aus.
- `rate` skaliert die Wiedergabegeschwindigkeit (`1` entspricht normaler Geschwindigkeit, `0.5` der halben Geschwindigkeit).
- `loop=true` wiederholt den Clip; ist die Schleife deaktiviert, wird das letzte Einzelbild für den
  Rest der Ebene gehalten.
- `Video` rendert nur Videobilder – füge Audio separat in Shrimply hinzu.
- Verwende für lokale Clips einen Pfad relativ zur `.ebi`-Datei. Entfernte Clips im
  Browser erfordern eine direkt ansteuerbare (seekable) HTTPS-URL mit aktiviertem CORS und freigegebenem `Content-Range`.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

## GPU-Effekte

`effects` führt eine Liste von GPU-Pixeleffekten der Reihe nach aus, nachdem ein `Image`,
ein `Video` oder eine mit `Material` hinterlegte `Box` gerendert wurde. Wende Pixeleffekte auf eine gesamte
[`Scene3D`](scene-3d.md)-Ebene an, um die Tiefenreihenfolge zu erhalten.

```ebi
mut exposure = 0
<Image src={texture} width={60%}
    effects={[Effect.color_correction(exposure=exposure, saturation=0.8), Effect.posterize(levels=12)]}/>
animate(exposure, to=1, duration=1.4s, ease="smootherstep")
```

Zu den verfügbaren Effekten gehören `Effect.color_correction` (`exposure` in Blendenstufen, `hue`
als Winkel, `gamma`/`saturation`/`value` standardmäßig `1`), `invert`,
`posterize`, `duotone`, `threshold` und `channel_mixer`.
