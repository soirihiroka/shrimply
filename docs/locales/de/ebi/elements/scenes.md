# 2D- und 3D-Szenen

`Scene2D` und `Scene3D` rahmen Elemente oder 3D-Objekte über eine animierbare Kamera ein und bieten passende Projektionsfunktionen, damit aufrechte 2D-Beschriftungen Weltkoordinaten verfolgen können.

| Dimension | Container | Kamera | Welt- ↔ Bildschirmprojektion |
| --- | --- | --- | --- |
| **2D** | `Scene2D(camera=...)` | `Camera2D(target=[0pt, 0pt], zoom=1, rotation=0deg)` | `project2d(point, camera)` und `unproject2d(pos, camera)` |
| **3D** | `Scene3D(camera=..., depth=1)` (Alias `Plot3D`) | `Camera3D(azimuth, elevation, roll, target, zoom, perspective, focal_distance)` | `project3d(point, camera, depth=depth)` |

Beide Container sind reguläre `Element`s, die du in der Größe anpassen, beschneiden (`overflow="hidden"`) und in eine [`Box`](../layout.md) setzen kannst. Halte feste HUD-Overlays und aufrechte Beschriftungen außerhalb des Szenencontainers, damit Kameradrehung und Zoom deren Typografie nicht verzerren.

## 2D-Szenen und Kameras

```ebi-scene
../scenes/camera.ebi
```

- `Camera2D(target=[x, y], zoom=1, rotation=0deg)` zentriert `target` im `Scene2D`-Viewport. `zoom` muss positiv bleiben; eine positive `rotation` dreht die Kamera im Uhrzeigersinn (wodurch sich der sichtbare Inhalt gegen den Uhrzeigersinn dreht).
- `project2d(point, camera)` bildet einen 2D-Weltpunkt auf Bildschirmkoordinaten relativ zur Ansichtsmitte ab (für aufrechte Beschriftungen wie *Finish* oben), und `unproject2d(position, camera)` bildet zurück. Beide akzeptieren reaktive `sig`-Werte.
- Verwende innerhalb oder außerhalb einer `Scene2D` [`Attach(...)`](../layout.md#attachments-and-layout-queries), wenn ein 2D-Element direkt den Layout-Grenzen eines anderen Elements folgen soll.

## 3D-Szenen und Geometrie

Platziere 3D-Körper, Meshes und [3D-Plots](../charts/3d-plots.md) gemeinsam in einer `Scene3D`, damit sie sich eine Live-Kamera und einen WebGPU-Tiefenpuffer teilen:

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

`Transform3D(object, scale=..., rotation=[rx, ry, rz], translation=[x, y, z])` wendet in dieser Reihenfolge gleichmäßige Skalierung, XYZ-Rotation und Verschiebung an; jede Eingabe akzeptiert ein Signal.

### Körper, Primitive und Meshes

| Konstruktor | Geometrie |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Quaderförmige Körper. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Gekrümmte Körper mit konfigurierbarem `radius` und `samples` (`smooth=true` auf `Sphere`, `Torus` oder `Dot3D` interpoliert Oberflächennormalen). |
| `Line3D(start, end)`, `Dot3D(point)`, `Arrow3D(start, end)` | Zylindrisches Segment, kugelförmiger Punktmarker und tiefengeprüfter Pfeil mit zur Kamera gerichteter Spitze. |
| `Mesh3D(points, triangles, normals=...)` | Indiziertes Dreiecks-Mesh (`[x, y, z]`-Punkte in Längeneinheiten, nullbasierte Indextripel, optionale `normals` pro Vertex und optionale [GPU-Mesh-Shader](../graphics/shaders.md#3d-mesh-shaders)). |
| `SurfaceGrid(points, columns)` | Oberfläche mit reaktiven Vertices, aufgebaut aus zeilenweise angeordneten Punkten mit fester Spaltenanzahl. |
| `Path3D`, `Scatter3D`, `Wireframe` | 3D-Polylinien mit Bildschirmbreite, Punktwolken und Mesh-Kanten. |

Körper und Meshes sind standardmäßig beleuchtet; übergib `lit=false` für flache, unbeleuchtete Farben oder verwende eine durchscheinende `Color` für Transparenz.

### 3D-Plots, Beschriftungen und Shader kombinieren

- `ThreeDAxes`-Objekte (`ax.frame()`, `ax.plot_surface(f)`, `ax.plot_parametric_curve(f)`) lassen sich direkt in `Scene3D` einbinden, und `ax.c2p([x, y, z])` wandelt Datenkoordinaten in Weltlängen um; siehe [3D-Plots und Felder](../charts/3d-plots.md).
- Binde die `position` einer Beschriftung außerhalb von `Scene3D` an `project3d(world_point, camera, depth=depth)`, damit sie dem 3D-Punkt folgt und dabei flach auf dem Bildschirm bleibt.
- Siehe [GPU-Shader](../graphics/shaders.md#3d-mesh-shaders).
