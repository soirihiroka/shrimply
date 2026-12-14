# Image et vidéo

Utilisez `<Image>` pour afficher des images bitmap, des SVG ou des
[textures](../types/textures.md) procédurales, et `<Video>` pour superposer des plans vidéo dans une
scène. Les deux prennent en charge le découpage arrondi, les modes `fit` et les `Effect` GPU par calque.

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

[Plan de fleur provenant de MDN](https://github.com/mdn/shared-assets/tree/main/videos) et [plan de bourdon par Роман Рябенко, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## Image

Passez une `Texture`, un chemin d’image local ou une URL HTTPS à `src`. `<Image>`
prend en charge tous les [formats bitmap décodés par `Texture`](../types/textures.md#creating-and-loading-textures)
ainsi que les chemins et URL SVG.

- Définissez une seule dimension (`width` ou `height`) pour conserver les proportions, ou définissez les deux
  avec `fit="cover"` pour un recadrage centré.
- L’arrondi (`radius`, `rounded-lg`, `rounded-full`) découpe l’image elle-même,
  y compris les textures et les SVG.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

Pour traiter directement les pixels avant l’affichage, chargez ou créez une
[Texture](../types/textures.md), ou générez des textures procédurales avec une
[fonction GPU](../functions.md#gpu-functions).

## Vidéo

La lecture d’un plan `<Video>` commence lorsque son calque apparaît.

- `offset` sélectionne l’horodatage de départ dans la source.
- `rate` ajuste la vitesse de lecture (`1` correspond à la vitesse normale, `0.5` à la demi-vitesse).
- `loop=true` répète le plan ; lorsque la boucle est désactivée, la dernière image est maintenue pendant le
  reste du calque.
- `Video` ne restitue que les images vidéo — ajoutez l’audio séparément dans Shrimply.
- Utilisez un chemin relatif au fichier `.ebi` pour les plans locaux. Dans le
  navigateur, les plans distants nécessitent une URL HTTPS permettant la recherche temporelle avec CORS activé et `Content-Range`
  exposé.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

## Effets GPU

`effects` exécute une liste d’effets de pixels GPU dans l’ordre après le rendu d’un élément `Image`,
`Video` ou `Box` reposant sur `Material`. Appliquez les effets de pixels à un calque
[`Scene3D`](scene-3d.md) entier pour préserver l’ordre de profondeur.

```ebi
mut exposure = 0
<Image src={texture} width={60%}
    effects={[Effect.color_correction(exposure=exposure, saturation=0.8), Effect.posterize(levels=12)]}/>
animate(exposure, to=1, duration=1.4s, ease="smootherstep")
```

Les effets disponibles incluent `Effect.color_correction` (`exposure` en diaphragmes, `hue`
sous forme d’angle, `gamma`/`saturation`/`value` valant `1` par défaut), `invert`,
`posterize`, `duotone`, `threshold` et `channel_mixer`.
