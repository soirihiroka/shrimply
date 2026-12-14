# Scene3D

Placez les objets 3D à l’intérieur d’un `Scene3D` pour leur associer une caméra et un tampon de profondeur partagés. Positionnez le calque obtenu sur le canevas avec les mêmes contrôles de mise en page et d’animation qu’une Box.

```ebi-demo-open
let block = Cube(84pt, fill=Color("blue2"))
let ball = Sphere(radius=39pt, samples=28, smooth=true, fill=Color("orange2"))
let ring = Torus(radius=62pt, tube_radius=12pt, samples=28, smooth=false, fill=Color("green3"))
let center = [72pt, 0pt, 0pt]
mut spin = 0deg
mut heading = -75deg
sig camera = Camera3D(azimuth=heading, elevation=22deg, zoom=0.82, perspective=true)
<Scene3D camera={camera}>
    {Transform3D(block, translation=[-101pt, 0pt, 0pt], rotation=[0deg, spin, spin])}
    {Transform3D(ball, translation=center)}
    {Transform3D(ring, translation=center, rotation=[68deg + spin, 0deg, 0deg])}
</Scene3D>
<Animation flow="parallel">
    {animate(spin, to=360deg, duration=6s, ease="linear")}
    <Animation flow="sequence">
        {animate(heading, to=-105deg, duration=3s, ease="smootherstep")}
        {animate(heading, to=-75deg, duration=3s, ease="smootherstep")}
    </Animation>
</Animation>
```

`Transform3D` applique une mise à l’échelle uniforme, une rotation selon x/y/z, puis une translation. Utilisez un signal pour toute entrée de transformation. La caméra accepte `azimuth`, `elevation`, `roll`, `target`, `zoom` et `focal_distance`. Activez `perspective` pour une projection en perspective.

## Géométrie

| Utiliser | Pour construire |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Des solides en forme de boîte. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Des solides arrondis avec un rayon et une résolution d’échantillonnage configurables. |
| `Line3D(start, end)`, `Dot3D(point)` | Un segment cylindrique ou un marqueur sphérique à un point du monde. |
| `Arrow3D(start, end)` | Une flèche testée en profondeur avec une pointe orientée vers l’écran. |
| `Mesh3D(points, triangles)` | Un maillage avec des indices de triangles à base zéro. Chaque point est `[x, y, z]` en unités de longueur. |
| `SurfaceGrid(points, columns)` | Une surface à partir de lignes de points, avec un nombre fixe de colonnes. |
| `Path3D`, `Scatter3D`, `Wireframe` | Des tracés, des marqueurs et des arêtes de maillage d’épaisseur définie à l’écran. |

Les solides et les maillages indexés sont ombrés par défaut. Utilisez `smooth=true` sur `Sphere`, `Torus` ou `Dot3D` pour interpoler l’éclairage sur la surface. Un `Mesh3D` peut fournir une direction dans `normals` pour chaque sommet. La démo centre une sphère à ombrage lissé dans l’ouverture d’un tore à ombrage plat. Le cube utilise également un ombrage plat. Passez `lit=false` pour conserver la couleur de remplissage spécifiée. Utilisez une couleur avec canal alpha pour la translucidité. WebGPU résout la visibilité opaque par échantillon et compose la géométrie translucide par mélange pondéré.

## Placer des graphiques et des annotations dans une scène

`ThreeDAxes.frame()`, `ax.plot_surface(f)` et `ax.plot_parametric_curve(f)` produisent des objets pour le même `Scene3D`. Utilisez `ax.c2p([x, y, z])` pour placer des solides aux coordonnées des données. Consultez [Graphiques 3D](charts/3d-plots.md) pour les transitions de caméra, les surfaces, les lignes de courant et les champs de vecteurs.

Pour qu’une étiquette droite suive un point de la scène, utilisez `project3d(point, camera, depth=depth)` pour sa position 2D. Placez une étiquette directement sur le canevas pour que sa position reste indépendante de la caméra.

## Shaders de maillage

Définissez `opaque = true` sur un `Mesh3D` dont le fragment shader ou le remplissage produit toujours
une couleur entièrement opaque afin que WebGPU puisse ignorer sa passe de transparence.

```ebi-demo-open
fn stretch(ctx: VertexContext): List<Length, 3> {
    let p = ctx.position
    return [p[0], p[1], p[2] * 1.4]
}

fn shade(ctx: FragmentContext): Color {
    let light = 0.25 + 0.75 * max(0, ctx.normal[0] * 0.6 + ctx.normal[2] * 0.8)
    return Rgb(0.3 * light, 0.7 * light, light)
}

let ball = Sphere(radius=54pt, smooth=true)
<Scene3D>
    {Mesh3D(ball.points, ball.triangles, normals=ball.normals, vertex=stretch, fragment=shade)}
</Scene3D>
```

### Océan animé

Le GPU génère trois niveaux de maillage comptant 289, 145 et 73 sommets de large.
Des triangles relient les niveaux voisins le long de leurs arêtes communes. Les bandes d’ondes s’atténuent
à mesure que leurs longueurs d’onde se rapprochent de l’espacement local du maillage ou des pixels.
Une houle longue et douce sous-tend deux bandes
d’échelle intermédiaire plus marquées ainsi qu’une couche plus fine de clapot géométrique. La houle longue et
les vagues principales utilisent un bruit de Perlin amélioré, suivis d’un bruit simplex pour les
vagues secondaires et le clapot. Une déformation simplex fait varier l’espacement et la direction des
crêtes. Le vertex shader déplace le maillage et calcule la diffusion sous-surfacique
pour les crêtes éclairées à contre-jour. Le fragment shader utilise le même champ d’ondes
pour la normale de surface, ajoute de l’écume fragmentée sur les crêtes élevées et exploite
`FragmentContext.pixel_size` pour filtrer huit octaves d’ondulations simplex.
Le ciel et les reflets de Fresnel échantillonnent le même panorama HDR chargé à distance.

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Source de la scène](../scenes/mesh_shaders.ebi) ·
[HDRI Kloppenheim 06 (Pure Sky), CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Octaves de bruit Blender](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
