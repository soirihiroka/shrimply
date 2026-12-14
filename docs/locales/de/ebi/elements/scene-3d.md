# Scene3D

Platziere 3D-Objekte innerhalb einer `Scene3D`, um ihnen eine gemeinsame Kamera und einen gemeinsamen Tiefenpuffer zu geben. Positioniere die resultierende Ebene auf der Zeichenfläche mit denselben Layout- und Animationssteuerungen wie eine Box.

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

`Transform3D` wendet zuerst eine gleichmäßige Skalierung, dann die X-/Y-/Z-Rotation und anschließend die Translation an. Verwende ein Signal für beliebige Transformations-Eingaben. Die Kamera akzeptiert `azimuth`, `elevation`, `roll`, `target`, `zoom` und `focal_distance`. Aktiviere `perspective` für eine perspektivische Projektion.

## Geometrie

| Verwende | Erzeugt |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Quaderförmige Körper. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Runde Körper mit konfigurierbarem Radius und Abtastauflösung. |
| `Line3D(start, end)`, `Dot3D(point)` | Ein zylindrisches Segment oder einen kugelförmigen Marker an einem Weltpunkt. |
| `Arrow3D(start, end)` | Einen tiefengeprüften Pfeil mit einer zum Bildschirm ausgerichteten Spitze. |
| `Mesh3D(points, triangles)` | Ein Mesh mit nullbasierten Dreiecksindizes. Jeder Punkt ist `[x, y, z]` in Längeneinheiten. |
| `SurfaceGrid(points, columns)` | Eine Fläche aus Punktreihen mit einer festen Spaltenanzahl. |
| `Path3D`, `Scatter3D`, `Wireframe` | Pfade, Marker und Mesh-Kanten mit Bildschirmbreite. |

Körper und indizierte Meshes sind standardmäßig schattiert. Verwende `smooth=true` bei `Sphere`, `Torus` oder `Dot3D`, um die Beleuchtung über die Oberfläche zu interpolieren. Ein `Mesh3D` kann in `normals` für jeden Vertex eine Richtung angeben. Die Demo zentriert eine glatt schattierte Kugel in der Öffnung eines flach schattierten Torus. Der Würfel ist ebenfalls flach schattiert. Übergib `lit=false`, um die angegebene Füllfarbe beizubehalten. Verwende eine Farbe mit Alpha-Kanal für Lichtdurchlässigkeit. WebGPU löst die Sichtbarkeit opaker Geometrie pro Sample auf und setzt durchscheinende Geometrie mittels gewichteter Überblendung zusammen.

## Plots und Beschriftungen in einer Szene platzieren

`ThreeDAxes.frame()`, `ax.plot_surface(f)` und `ax.plot_parametric_curve(f)` erzeugen Objekte für dieselbe `Scene3D`. Verwende `ax.c2p([x, y, z])`, um Körper an Datenkoordinaten zu platzieren. Siehe [3D-Plots](charts/3d-plots.md) für Kameraübergänge, Oberflächen, Stromlinien und Vektorfelder.

Um eine aufrechte Beschriftung einem Punkt in der Szene folgen zu lassen, verwende `project3d(point, camera, depth=depth)` für ihre 2D-Position. Platziere eine Beschriftung direkt auf der Zeichenfläche, damit ihre Position unabhängig von der Kamera bleibt.

## Mesh-Shader

Setze `opaque = true` bei einem `Mesh3D`, dessen Fragment-Shader oder Füllung immer eine
vollständig opake Farbe ausgibt, damit WebGPU den Transparenzdurchlauf überspringen kann.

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

### Animierter Ozean

Die GPU erzeugt drei Mesh-Stufen mit jeweils 289, 145 und 73 Vertices Breite.
Dreiecke verbinden benachbarte Stufen entlang ihrer gemeinsamen Kanten. Wellenbänder blenden aus,
sobald sich ihre Wellenlängen dem lokalen Mesh- oder Pixelabstand nähern.
Eine sanfte lange Dünung liegt unter zwei stärkeren
Bändern mittlerer Größe und einer feineren Schicht geometrischer Kabbelung. Die lange Dünung und die
Primärwellen verwenden verbessertes Perlin-Rauschen, gefolgt von Simplex-Rauschen für die
Sekundärwellen und die Kabbelung. Ein Simplex-Warp variiert Abstand und Richtung
der Wellenkämme. Der Vertex-Shader verschiebt das Mesh und berechnet Subsurface Scattering
für von hinten beleuchtete Kämme. Der Fragment-Shader nutzt dasselbe Wellenfeld
für die Oberflächennormale, fügt auf hohen Kämmen brechende Schaumkronen hinzu und verwendet
`FragmentContext.pixel_size`, um acht Oktaven von Simplex-Kräuselungen zu filtern.
Der Himmel und die Fresnel-Reflexionen tasten dasselbe aus der Ferne geladene HDR-Panorama ab.

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Szenenquelle](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Blender-Rauschoktaven](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
