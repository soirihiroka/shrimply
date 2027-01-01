# Image et vidéo

Utilisez `<Image>` pour afficher des images matricielles, des SVG, des [textures](../graphics/textures.md) procédurales ou des [shaders de pixels 2D](../graphics/shaders.md#2d-pixel-shaders), `<Video>` pour superposer des clips vidéo dans une scène et `<QrCode>` pour afficher des codes QR scannables conformes à ISO/IEC 18004. Les trois prennent en charge le découpage arrondi, les modes `fit` et les [effets `Effect` de pixels GPU](../graphics/materials-and-effects.md#gpu-pixel-effects) par calque.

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

**Inochi2D**

Placez un fichier `.inp` ou `.inx` local à côté du fichier Ebi. Utilisez les noms exacts des paramètres et des nœuds physiques de votre rig. L'exemple suivant tourne la tête, relâche tous les moteurs physiques, puis les redémarre.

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

Les temps suivent l'horloge de lecture de l'élément. Les valeurs utilisent les plages de paramètres du rig. Réglez `y` sur zéro pour un paramètre unidimensionnel. Chaque piste interpole linéairement à partir de sa valeur par défaut et maintient sa dernière image clé. La physique démarre activée sauf si vous définissez `physics={false}`. Remplacez `*` par le nom d'un moteur pour ne contrôler que celui-ci. Le dernier commutateur applicable l'emporte. Lorsqu'il est désactivé, un moteur laisse son paramètre cible disponible pour une animation directe.

Le moteur de rendu prend en charge les textures PNG et TGA, les parties, les composites, les groupes de maillages et la physique de pendule simple. Il redessine le maillage déformé à la taille de sortie. Les animations intégrées au modèle et les textures BC7 ne sont pas prises en charge.

## Code QR

Utilisez `<QrCode>` pour placer un code QR net et scannable conforme à ISO/IEC 18004 directement dans une scène, ou [`Texture.qr_code`](../graphics/textures.md#creating-and-loading-textures) pour en générer un sous forme de `Texture` destinée à la composition, aux filtres ou aux matériaux 3D.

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

| `ec` | Capacité de récupération | Usage courant |
| --- | --- | --- |
| `"L"` | ~7 % | Symbole le plus compact lorsque le contraste d’impression ou d’affichage est net. |
| `"M"` | ~15 % (par défaut) | Compromis polyvalent entre densité et robustesse. |
| `"Q"` | ~25 % | Meilleure tolérance au bruit ou aux petits écrans. |
| `"H"` | ~30 % | Redondance maximale, utile lors de la superposition d’un badge ou d’un logo au centre. |

- `quiet_zone` définit la largeur de la bordure claire en modules (`4` par défaut, `0` sans bordure).
- `dark` et `light` acceptent n’importe quelle `Color` (ou une chaîne de couleur abrégée comme `dark="blue5"` et `light="transparent"` dans les balises XML).
- `module_size` définit la taille en pixels de chaque module carré (`1` par défaut, qui se redimensionne nettement par échantillonnage au plus proche voisin).
- Omettez `version` (`1..40`) et `mask` (`0..7`) pour un dimensionnement minimal et un choix de masque automatiques ; passez `boost_ec=true` (ou simplement `boost_ec` dans les balises) pour relever automatiquement le niveau de correction d’erreurs lorsqu’il tient encore dans la version choisie.
- `fit` vaut `"contain"` par défaut afin que les modules restent carrés dans un cadre non carré.
- Toutes les options QR acceptent les signaux réactifs et partagent le cache de `Texture.qr_code`.
