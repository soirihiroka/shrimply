# Shaders

Écrivez des fonctions Ebi typées qui compilent vers des shaders WebGPU pour les textures 2D,
les matériaux de boîte et les maillages 3D programmables, en utilisant [l’application partielle](../functions.md#partial-application)
pour lier constantes et uniforms `sig` dynamiques par leur nom.

## Shaders de pixels 2D

Toute fonction Ebi pure ou `<sig>` prenant `ctx: ShaderContext` et renvoyant une
`Color` peut piloter `ShaderTexture(shader=...)` ou
[`Material.shader(shader=...)`](materials-and-effects.md#surface-materials) :

```ebi-demo-open
fn<sig> rings(ctx: ShaderContext, sig phase: Number, shadow: Color, tint: Color): Color {
    let x = ctx.aspect * (2 * ctx.u - 1) - 0.26 * cos(phase)
    let y = 2 * ctx.v - 1 - 0.26 * sin(phase)
    let distance = hypot(x, y)
    let wave = 0.5 + 0.5 * cos(20 * distance - 3 * phase)
    let glow = wave * wave / (1 + 1.15 * distance * distance)
    return Rgb(
        lerp(shadow.to_rgb().red, tint.to_rgb().red, glow),
        lerp(shadow.to_rgb().green, tint.to_rgb().green, glow),
        lerp(shadow.to_rgb().blue, tint.to_rgb().blue, glow),
    )
}

fn<sig> plasma(ctx: ShaderContext, sig phase: Number): Color {
    let x = ctx.aspect * (2 * ctx.u - 1)
    let y = 2 * ctx.v - 1
    let flow_x = x + 0.38 * sin(2 * y + 0.95 * cos(3 * x + phase))
    let flow_y = y + 0.33 * cos(2.4 * x - 0.95 * sin(3 * y - phase))
    let current = sin(3.8 * flow_x + 2.6 * flow_y + 1.4 * sin(2.7 * flow_y - phase))
    let shear = cos(1.7 * flow_x - 4.6 * flow_y + 1.2 * sin(2.1 * flow_x + phase))
    let seam = sin(4.5 * flow_y + 2.4 * flow_x + 1.6 * current)
    let glow = 0.5 + 0.24 * current + 0.18 * shear + 0.08 * seam
    let rim = 1 - abs(seam)
    let hue = TAU * (0.56 + 0.89 * glow - 0.21 * shear)
    let highlight = glow * glow * (0.6 * glow + 0.18 * rim * rim)
    let chroma = 0.5 * glow * (1 - highlight)
    return Rgb(
        highlight + chroma * (1 + cos(hue)),
        highlight + chroma * (1 + cos(hue - TAU / 3)),
        highlight + chroma * (1 + cos(hue + TAU / 3)),
    )
}

mut progress = 0
sig phase = TAU * progress
let ripple_shader = rings(phase=phase, shadow=Color("dark4"), tint=Color("blue1"))
let plasma_shader = plasma(phase=phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader=ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader=plasma_shader)}/>
    </Box>
</Box>
animate(progress, to=1, duration=6s, ease="linear")
```

### `ShaderContext` et sous-ensemble shader

- `ctx.u`, `ctx.v` et `ctx.uv` sont des coordonnées normalisées dans `0..1`
  depuis le coin supérieur gauche ; `ctx.resolution` vaut `[width, height]` en
  pixels ; `ctx.aspect` vaut `width / height` ; `ctx.dpi` est la résolution DPI du viewport.
- Omettez `size` sur `ShaderTexture(shader=...)` pour adapter automatiquement la taille en pixels
  à l’[`Image`](../elements/media.md) qui l’affiche, ou passez `size=[w, h]` pour
  générer une [`Texture`](textures.md) de taille fixe.
- `Number` sans unité, `Bool`, `Color` et `List` numériques de taille fixe.
  Les arguments `sig` liés sont rééchantillonnés à chaque image.
- Arithmétique, comparaisons, `let`, `if`, `return`, indexation de liste par
  indice constant, `Rgb`, `Color` littéral, lectures de canaux `.to_rgb()`,
  fonctions mathématiques partagées et appels à des fonctions auxiliaires pures
  (évaluées en flottants 32 bits sur le GPU).
- `shader_wgsl(shader=ripple_shader)` renvoie la chaîne source du shader de calcul
  WGSL compilé sans déclencher de passe GPU.

## Mathématiques et bruit partagés entre CPU et GPU

Les expressions Ebi ordinaires et les shaders GPU partagent les opérations scalaires (`fract`,
`lerp`, `smoothstep`, `clamp`, trigonométrie), les opérations vectorielles sur des listes
numériques de 2 à 4 éléments (`dot`, `norm`, `normalize` et `cross` à 3 éléments, où
la normalisation d’un vecteur nul renvoie zéro), ainsi que le bruit de gradient 2D avec
dérivées analytiques :

| Fonction | Renvoie | Réseau et interpolation |
| --- | --- | --- |
| `perlin_noise([x, y])` | `[value, dx, dy]` | Bruit de Perlin amélioré avec interpolation quintique sur un réseau carré. |
| `simplex_noise([x, y])` | `[value, dx, dy]` | Bruit de gradient simplex avec atténuation radiale sur un réseau triangulaire. |

## Shaders de maillage 3D

[`Mesh3D`](../elements/scenes.md#3d-scenes-and-geometry) prend en charge quatre étapes
GPU optionnelles, soit pour déplacer et ombrer un maillage existant, soit pour générer
sommets et triangles de manière procédurale sur le GPU. Définissez `opaque=true` lorsque
la sortie de fragment est toujours totalement opaque afin d’ignorer la passe de transparence.

| Paramètre de `Mesh3D` | Paramètre de contexte | Type de retour | Rôle |
| --- | --- | --- | --- |
| `vertex` | `ctx: VertexContext` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | `List<Length, 3>` ou `{position: List<Length, 3>, varying: V}` | Déplacer les sommets en espace objet et émettre optionnellement jusqu’à 8 composantes `varying` interpolées. |
| `fragment` | `ctx: FragmentContext` (`{position, normal, front_facing: Bool, pixel_size: Length}`), plus `varying: V` optionnel | `Color` | Ombrer chaque fragment ; peut lier jusqu’à 4 arguments [`Texture`](textures.md) et appeler `tex.sample(uv, repeat_x=...)`. |
| `generate_vertex` (avec `vertex_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `MeshVertex` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | Construire les sommets du maillage de façon procédurale sur le GPU sans transférer de listes de sommets depuis le CPU. |
| `generate_triangle` (avec `triangle_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `List<Number, 3>` | Émettre des triplets d’indices de sommets indexés à partir de zéro `[i0, i1, i2]` sur le GPU. |

### Déformation des sommets et des fragments

```ebi-scene
../scenes/mesh_ball.ebi
```

### Génération procédurale de maillage sur GPU (océan)

Maillage océanique procédural généré sur le GPU avec `generate_vertex` et `generate_triangle` :

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Source de la scène](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Octaves de bruit Blender](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
