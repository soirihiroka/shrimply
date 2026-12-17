# Scènes 2D et 3D

`Scene2D` et `Scene3D` cadrent des éléments ou des objets 3D à travers une caméra animable et exposent des fonctions de projection correspondantes afin que des légendes 2D droites puissent suivre des points de l’espace monde.

| Dimension | Conteneur | Caméra | Projection monde ↔ écran |
| --- | --- | --- | --- |
| **2D** | `Scene2D(camera=...)` | `Camera2D(target=[0pt, 0pt], zoom=1, rotation=0deg)` | `project2d(point, camera)` et `unproject2d(pos, camera)` |
| **3D** | `Scene3D(camera=..., depth=1)` (alias `Plot3D`) | `Camera3D(azimuth, elevation, roll, target, zoom, perspective, focal_distance)` | `project3d(point, camera, depth=depth)` |

Les deux conteneurs sont des `Element` ordinaires que vous pouvez dimensionner, découper (`overflow="hidden"`) et placer dans un [`Box`](../layout.md). Gardez les superpositions HUD fixes et les étiquettes droites en dehors du conteneur de scène afin que la rotation et le zoom de la caméra ne déforment pas leur typographie.

## Scènes et caméras 2D

```ebi-scene
../scenes/camera.ebi
```

- `Camera2D(target=[x, y], zoom=1, rotation=0deg)` centre `target` dans la fenêtre d’affichage de `Scene2D`. `zoom` doit rester positif ; une valeur positive de `rotation` fait tourner la caméra dans le sens horaire (faisant tourner le contenu visible dans le sens antihoraire).
- `project2d(point, camera)` convertit un point du monde 2D en coordonnées écran relatives au centre de la vue (pour des étiquettes droites comme *Finish* ci-dessus), et `unproject2d(position, camera)` effectue la conversion inverse. Les deux acceptent des valeurs `sig` réactives.
- À l’intérieur ou à l’extérieur d’un `Scene2D`, utilisez [`Attach(...)`](../layout.md#attachments-and-layout-queries) lorsqu’un élément 2D doit suivre directement les limites de mise en page d’un autre élément.

## Scènes et géométrie 3D

Placez les solides 3D, les maillages et les [graphiques 3D](../charts/3d-plots.md) dans un même `Scene3D` afin qu’ils partagent une caméra active et un tampon de profondeur WebGPU :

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

`Transform3D(object, scale=..., rotation=[rx, ry, rz], translation=[x, y, z])` applique dans cet ordre une mise à l’échelle uniforme, une rotation XYZ et une translation ; chaque entrée accepte un signal.

### Solides, primitives et maillages

| Constructeur | Géométrie |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Solides parallélépipédiques. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Solides courbes avec `radius` et `samples` configurables (`smooth=true` sur `Sphere`, `Torus` ou `Dot3D` interpole les normales de surface). |
| `Line3D(start, end)`, `Dot3D(point)`, `Arrow3D(start, end)` | Segment cylindrique, marqueur ponctuel sphérique et flèche testée en profondeur dotée d’une pointe orientée vers l’écran. |
| `Mesh3D(points, triangles, normals=...)` | Maillage triangulaire indexé (points `[x, y, z]` en unités de longueur, triplets d’indices à base zéro, `normals` optionnelles par sommet et [shaders de maillage GPU](../graphics/shaders.md#3d-mesh-shaders) optionnels). |
| `SurfaceGrid(points, columns)` | Surface à sommets dynamiques construite à partir de points rangés par lignes avec un nombre fixe de colonnes. |
| `Path3D`, `Scatter3D`, `Wireframe` | Polylignes 3D d’épaisseur écran, nuages de points et arêtes de maillage. |

Les solides et les maillages sont éclairés par défaut ; passez `lit=false` pour une couleur plate sans éclairage, ou utilisez une `Color` translucide pour la transparence.

### Combiner graphiques 3D, étiquettes et shaders

- Les objets `ThreeDAxes` (`ax.frame()`, `ax.plot_surface(f)`, `ax.plot_parametric_curve(f)`) se montent directement dans `Scene3D`, et `ax.c2p([x, y, z])` convertit les coordonnées de données en longueurs monde ; consultez [Graphiques et champs 3D](../charts/3d-plots.md).
- Liez la propriété `position` d’une étiquette à `project3d(world_point, camera, depth=depth)` en dehors de `Scene3D` pour qu’elle suive le point 3D tout en restant à plat sur l’écran.
- Consultez [Shaders GPU](../graphics/shaders.md#3d-mesh-shaders).
