# Sceny 2D i 3D

`Scene2D` i `Scene3D` kadrują elementy lub obiekty 3D przez animowaną kamerę oraz udostępniają odpowiadające im funkcje rzutowania, dzięki którym pionowe etykiety 2D mogą śledzić punkty w przestrzeni świata.

| Wymiar | Kontener | Kamera | Rzutowanie świat ↔ ekran |
| --- | --- | --- | --- |
| **2D** | `Scene2D(camera=...)` | `Camera2D(target=[0pt, 0pt], zoom=1, rotation=0deg)` | `project2d(point, camera)` oraz `unproject2d(pos, camera)` |
| **3D** | `Scene3D(camera=..., depth=1)` (alias `Plot3D`) | `Camera3D(azimuth, elevation, roll, target, zoom, perspective, focal_distance)` | `project3d(point, camera, depth=depth)` |

Oba kontenery to zwykłe elementy `Element`, które można skalować, przycinać (`overflow="hidden"`) i umieszczać wewnątrz [`Box`](../layout.md). Stałe nakładki HUD oraz wyprostowane etykiety trzymaj poza kontenerem sceny, aby obrót i przybliżenie kamery nie zniekształcały ich typografii.

## Sceny i kamery 2D

```ebi-scene
../scenes/camera.ebi
```

- `Camera2D(target=[x, y], zoom=1, rotation=0deg)` wyśrodkowuje `target` w oknie widoku `Scene2D`. Wartość `zoom` musi pozostać dodatnia; dodatnia `rotation` obraca kamerę zgodnie z ruchem wskazówek zegara (obracając widoczną zawartość przeciwnie do ruchu wskazówek zegara).
- `project2d(point, camera)` odwzorowuje punkt świata 2D na współrzędne ekranowe względem środka widoku (dla prostych etykiet takich jak *Finish* powyżej), a `unproject2d(position, camera)` działa w przeciwną stronę. Obie funkcje akceptują reaktywne wartości `sig`.
- Wewnątrz lub na zewnątrz `Scene2D` użyj [`Attach(...)`](../layout.md#attachments-and-layout-queries), gdy jeden element 2D powinien bezpośrednio podążać za granicami układu innego elementu.

## Sceny i geometria 3D

Umieść bryły 3D, siatki i [wykresy 3D](../charts/3d-plots.md) w jednym `Scene3D`, aby współdzieliły aktywną kamerę oraz bufor głębokości WebGPU:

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

`Transform3D(object, scale=..., rotation=[rx, ry, rz], translation=[x, y, z])` stosuje w tej kolejności jednorodne skalowanie, obrót XYZ i translację; każdy parametr akceptuje sygnał.

### Bryły, prymitywy i siatki

| Konstruktor | Geometria |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Bryły prostopadłościenne. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Bryły zakrzywione z konfigurowalnymi parametrami `radius` i `samples` (`smooth=true` na `Sphere`, `Torus` lub `Dot3D` interpoluje normalne powierzchni). |
| `Line3D(start, end)`, `Dot3D(point)`, `Arrow3D(start, end)` | Cylindryczny odcinek, sferyczny znacznik punktu oraz strzałka z testem głębokości i grotem skierowanym ku ekranowi. |
| `Mesh3D(points, triangles, normals=...)` | Indeksowana siatka trójkątów (punkty `[x, y, z]` w jednostkach długości, indeksowane od zera trójki wierzchołków, opcjonalne `normals` dla wierzchołków oraz opcjonalne [shadery siatek GPU](../graphics/shaders.md#3d-mesh-shaders)). |
| `SurfaceGrid(points, columns)` | Powierzchnia z aktywnymi wierzchołkami zbudowana z punktów ułożonych wierszami o stałej liczbie kolumn. |
| `Path3D`, `Scatter3D`, `Wireframe` | Łamane 3D o szerokości ekranowej, chmury punktów i krawędzie siatek. |

Bryły i siatki są domyślnie oświetlone; przekaż `lit=false`, aby uzyskać płaski nieoświetlony kolor, lub użyj półprzezroczystego `Color` dla przezroczystości.

### Łączenie wykresów 3D, etykiet i shaderów

- Obiekty `ThreeDAxes` (`ax.frame()`, `ax.plot_surface(f)`, `ax.plot_parametric_curve(f)`) montuje się bezpośrednio wewnątrz `Scene3D`, a `ax.c2p([x, y, z])` przelicza współrzędne danych na długości świata; zobacz [Wykresy i pola 3D](../charts/3d-plots.md).
- Powiąż `position` etykiety z `project3d(world_point, camera, depth=depth)` poza `Scene3D`, aby śledziła punkt 3D, pozostając płasko na ekranie.
- Zobacz [Shadery GPU](../graphics/shaders.md#3d-mesh-shaders).
