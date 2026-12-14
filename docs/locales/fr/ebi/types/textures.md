# Textures

`Texture` est un tampon de pixels 2D immuable que vous pouvez créer par code, charger depuis un chemin local ou une URL, générer sur le GPU avec une [fonction GPU](../functions.md#gpu-functions), traiter de manière réactive avec des signaux et afficher dans un élément [`Image`](../elements/media.md).

```ebi-demo-open
let tile = Texture(size=[2,2], pixels=[Color("blue5"), Color("orange3"), Color("orange3"), Color("blue5")])
let texture = tile.resize(size=[24,24], filter="nearest").tile(size=[72,72])
mut hue = 0deg
sig processed = texture.hue(hue)
<Image src={texture} width={124pt} position={[-90pt,0pt]}/>
<Image src={processed} width={124pt} position={[90pt,0pt]}/>
animate(hue, to=120deg, duration=1.6s, ease="smootherstep")
animate(hue, to=0deg, duration=1.6s, ease="smootherstep")
```

Les deux images partagent la même texture de base tandis que le signal `hue` met uniquement à jour la copie de droite.

## Création et chargement de textures

```ebi-signature
read<Texture>(path: String): Texture
Texture(size: List<Number, 2>, pixels?: List<Color>, fill?: Color): Texture
```

`read<Texture>` accepte soit un chemin relatif au fichier `.ebi` (tel que `"images/earth.jpg"`), soit une URL HTTPS (dans le navigateur, le serveur doit autoriser CORS). Les images matricielles distantes partagent le même cache mémoire borné par session que les autres appels `read`.

Formats matriciels pris en charge : PNG, JPEG, AVIF, WebP, HEIF/HEIC, JPEG XL, GIF, BMP, TIFF, ICO, Radiance HDR, OpenEXR, DDS, Netpbm (PBM, PGM, PPM, PAM), Farbfeld et TGA. Les images animées chargent leur image par défaut ou leur première image.

Les dimensions d’une texture sont exprimées en pixels entiers, jusqu’à 4096 par axe (dans la limite des ressources de l’hôte). Passez `pixels` par ordre de ligne (*row-major*) ou `fill` pour une couleur unie (transparente par défaut).

```ebi
let photo = read<Texture>("images/earth.jpg")
<Image src={photo.grayscale()} width={170pt} height={170pt} fit="cover" rounded-lg/>
```

## Géométrie et filtres

```ebi-signature
texture.size(): List<Number, 2>
texture.pixel(at: List<Number, 2>): Color
texture.sample(uv: List<Number, 2>, repeat_x: Bool = false): List<Number, 4>
texture.crop(min: List<Number, 2>, size: List<Number, 2>): Texture
texture.resize(size: List<Number, 2>, filter: "nearest" | "triangle" | "catmull-rom" | "gaussian" | "lanczos3" = "lanczos3"): Texture
texture.flip(axes: "x" | "y" | "xy" = "x"): Texture
texture.rotate(angle: Angle = 90deg, expand: Bool = true, filter: "nearest" | "triangle" = "triangle", fill: Color = Color("transparent")): Texture
texture.pad(size: List<Number, 2>, at?: List<Number, 2>, fill: Color = Color("transparent")): Texture
texture.tile(size: List<Number, 2>): Texture
texture.blur(radius: Number = 2): Texture
texture.sharpen(radius: Number = 2, amount: Number = 1, threshold: Number = 0): Texture
```

Les coordonnées sont en pixels. `crop` et `pixel` exigent des entiers positifs ou nuls, `pad` centre par défaut, la rotation s’effectue dans le sens horaire et le filtrage traite le canal alpha en lumière linéaire.

`sample` utilise des coordonnées normalisées avec `[0, 0]` en haut à gauche et effectue une interpolation bilinéaire en RGBA linéaire à alpha non prémultiplié. Les images HDR peuvent renvoyer des valeurs RGB supérieures à 1. Définissez `repeat_x=true` pour boucler au niveau de la jonction d’un panorama. La coordonnée verticale est bornée au bord. Liez des textures comme paramètres d’une [fonction de fragment de maillage](../elements/scene-3d.md#mesh-shaders) pour les échantillonner sur le GPU. Une fonction de fragment peut utiliser jusqu’à quatre textures distinctes.

Passez un signal pour animer les paramètres de filtre au fil du temps :

```ebi
let pattern = tile.resize(size=[12,12], filter="nearest").tile(size=[72,72])
mut radius = 0
sig filtered = pattern.blur(radius=radius)
<Image src={filtered} width={162pt}/>
animate(radius, to=4, duration=1.4s, ease="smootherstep")
```

## Couleur, masques et composition

```ebi-signature
texture.grayscale(): Texture
texture.invert(): Texture
texture.brightness(factor: Number = 1): Texture
texture.contrast(factor: Number = 1): Texture
texture.saturation(factor: Number = 1): Texture
texture.hue(angle: Angle): Texture
texture.blend(other: Texture, amount: Number = 0.5, space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab"): Texture
texture.composite(over: Texture, at: List<Number, 2> = [0, 0], mode: String = "normal", opacity: Number = 1): Texture
texture.mask(mask: Texture, channel: "alpha" | "luma" = "alpha"): Texture
texture.with_alpha(alpha: Number | Texture, channel: "alpha" | "luma" = "alpha"): Texture
texture.cutout(threshold: Number = 0.5): Texture
texture.draw(content: Element): Texture
```

- Les facteurs sont positifs ou nuls (`1` laisse le canal inchangé).
- `blend` exige des dimensions identiques et utilise les mêmes espaces colorimétriques que [`Color.mix`](colors.md#mix-two-colors).
- `mask` multiplie l’alpha à l’aide d’une texture de masque de même taille (`channel="alpha"` ou `"luma"`), `with_alpha` remplace l’alpha et `cutout` produit un alpha binaire.
- `composite` superpose une texture de taille quelconque à un décalage en pixels signé et la découpe aux limites de la texture de base.
- `draw` précalcule un instantané d’un `Element` 2D avec le moteur de rendu WebGPU d’Ebi (utilisez des images matricielles ou des formes Ebi plutôt que des SVG, et donnez une `size` explicite à `ShaderTexture`) :

```ebi
let mask = Texture(size=[96,96]).draw(
    <Box w-54 h-54 rounded-full fill="white" x_align={Align.Center} y_align={Align.Center}/>
)
let accent = Texture(size=[24,24], fill=Color("orange3")).with_alpha(alpha=0.8)
let layered = pattern.mask(mask=mask).composite(over=accent, at=[56,56])
```

Toutes les méthodes de `Texture` renvoient des valeurs immuables et acceptent des signaux. Pour afficher des images, des SVG, des vidéos et des `Effect` GPU par calque, voir [Image et Vidéo](../elements/media.md).
