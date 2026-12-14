# Immagini e video

Usa `<Image>` per visualizzare immagini bitmap, SVG o [texture](../types/textures.md) procedurali, e `<Video>` per sovrapporre clip video in una scena. Entrambi supportano il ritaglio arrotondato, le modalità `fit` ed `Effect` GPU per singolo livello.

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

[Clip del fiore da MDN](https://github.com/mdn/shared-assets/tree/main/videos) e [clip del bombo di Роман Рябенко, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## Immagine

Passa una `Texture`, un percorso immagine locale o un URL HTTPS a `src`. `<Image>` supporta tutti i [formati bitmap decodificati da `Texture`](../types/textures.md#creating-and-loading-textures), oltre a percorsi e URL SVG.

- Imposta una sola dimensione (`width` o `height`) per preservare le proporzioni, oppure impostale entrambe con `fit="cover"` per un ritaglio centrato.
- L’arrotondamento (`radius`, `rounded-lg`, `rounded-full`) ritaglia l’immagine stessa, incluse texture e SVG.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

Per elaborare direttamente i pixel prima della visualizzazione, carica o crea una [Texture](../types/textures.md), oppure genera texture procedurali con una [funzione GPU](../functions.md#gpu-functions).

## Video

Una clip `<Video>` inizia la riproduzione quando il relativo livello appare.

- `offset` seleziona il timestamp iniziale nella sorgente.
- `rate` scala la velocità di riproduzione (`1` è la velocità normale, `0.5` è metà velocità).
- `loop=true` ripete la clip; con la ripetizione disattivata, l’ultimo fotogramma rimane fisso per il resto della durata del livello.
- `Video` renderizza solo i fotogrammi video: aggiungi l’audio separatamente in Shrimply.
- Usa un percorso relativo al file `.ebi` per le clip locali. Le clip remote nel browser richiedono un URL HTTPS ricercabile con CORS abilitato e `Content-Range` esposto.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

## Effetti GPU

`effects` esegue in ordine una lista di effetti pixel GPU dopo il rendering di un `Image`, di un `Video` o di un `Box` basato su `Material`. Applica gli effetti pixel a un intero livello [`Scene3D`](scene-3d.md) per preservare l’ordinamento di profondità.

```ebi
mut exposure = 0
<Image src={texture} width={60%}
    effects={[Effect.color_correction(exposure=exposure, saturation=0.8), Effect.posterize(levels=12)]}/>
animate(exposure, to=1, duration=1.4s, ease="smootherstep")
```

Gli effetti disponibili includono `Effect.color_correction` (`exposure` in stop, `hue` come angolo, `gamma`/`saturation`/`value` con valore predefinito `1`), `invert`, `posterize`, `duotone`, `threshold` e `channel_mixer`.
