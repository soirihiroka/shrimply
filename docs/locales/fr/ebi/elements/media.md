# Image et vidéo

Utilisez `<Image>` pour afficher des images matricielles, des SVG, des [textures](../graphics/textures.md) procédurales ou des [shaders de pixels 2D](../graphics/shaders.md#2d-pixel-shaders), et `<Video>` pour superposer des clips vidéo dans une scène. Les deux prennent en charge le découpage arrondi, les modes `fit` et les [effets `Effect` de pixels GPU](../graphics/materials-and-effects.md#gpu-pixel-effects) par calque.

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

[Clip de fleur issu de MDN](https://github.com/mdn/shared-assets/tree/main/videos) et [clip de bourdon par Роман Рябенко, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## Image

Passez une `Texture`, `ShaderTexture(...)`, un chemin relatif au fichier `.ebi` ou une URL HTTPS à `src`. `<Image>` accepte tous les [formats matriciels décodés par `Texture`](../graphics/textures.md#creating-and-loading-textures) ainsi que les fichiers et URL SVG.

- Définissez `width` ou `height` pour conserver le rapport d’aspect, ou définissez les deux avec `fit="cover"` pour un recadrage centré.
- L’arrondi des coins (`radius`, `rounded-lg`, `rounded-full`) découpe aussi bien les textures que les images matricielles et les SVG.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

### Animer une partie d’un SVG

Ciblez l’`id` d’un élément ou d’un groupe SVG dessinable (sans `#`) à l’aide de `part="needle"` pour ne rendre que ce sous-arbre et de `exclude="needle"` pour rendre tout le reste. Les deux calques conservent le viewBox du SVG, les transformations parentes, les masques et les découpages, et pivotent autour du centre du cadre de l’image (comme dans ce [SVG de cadran](../../img/ebi-dial.svg)) :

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

Chaque `<Image>` sélectionne au plus un `id` unique dans l’arbre de dessin principal (les identifiants dans `<defs>`, manquants ou dupliqués échouent lors de la préparation).

## Vidéo

Un calque `<Video>` commence sa lecture dès qu’il est monté sur la timeline :

- `offset` choisit l’horodatage de départ dans le média source.
- `rate` ajuste la vitesse de lecture (`1` correspond à la vitesse normale, `0.5` à la demi-vitesse).
- `loop=true` répète en continu ; lorsque la valeur est `false`, la dernière image reste figée.
- `<Video>` ne rend que les images visuelles ; placez la bande sonore sur une piste audio dans Shrimply.
- Les clips distants dans le navigateur nécessitent une URL HTTPS navigable (seekable) avec CORS activé et l’en-tête `Content-Range` exposé.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```
