# Scene3D

Umieść obiekty 3D wewnątrz `Scene3D`, aby nadać im wspólną kamerę i bufor głębi. Ustaw wynikową warstwę na płótnie za pomocą tych samych kontrolek układu i animacji co w przypadku elementu Box.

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

`Transform3D` stosuje kolejno jednolitą skalę, obrót wokół osi x/y/z, a następnie translację. Dla dowolnego parametru wejściowego transformacji możesz użyć sygnału. Kamera przyjmuje parametry `azimuth`, `elevation`, `roll`, `target`, `zoom` oraz `focal_distance`. Włącz `perspective`, aby uzyskać rzutowanie perspektywiczne.

## Geometria

| Użyj | Aby zbudować |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Bryły prostopadłościenne. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Bryły obrotowe z konfigurowalnym promieniem i rozdzielczością próbkowania. |
| `Line3D(start, end)`, `Dot3D(point)` | Odcinek walcowy lub sferyczny znacznik w punkcie przestrzeni świata. |
| `Arrow3D(start, end)` | Strzałkę z testem głębi i grotem skierowanym do ekranu. |
| `Mesh3D(points, triangles)` | Siatkę z indeksami trójkątów liczonymi od zera. Każdy punkt to `[x, y, z]` w jednostkach długości. |
| `SurfaceGrid(points, columns)` | Powierzchnię z wierszy punktów o stałej liczbie kolumn. |
| `Path3D`, `Scatter3D`, `Wireframe` | Ścieżki o szerokości ekranowej, znaczniki oraz krawędzie siatki. |

Bryły i siatki indeksowane są domyślnie cieniowane. Użyj `smooth=true` w `Sphere`, `Torus` lub `Dot3D`, aby interpolować oświetlenie na powierzchni. `Mesh3D` może dostarczyć jeden kierunek w `normals` dla każdego wierzchołka. Przykład demonstracyjny wyśrodkowuje gładko cieniowaną kulę w otworze płasko cieniowanego torusa. Sześcian również jest cieniowany płasko. Przekaż `lit=false`, aby zachować określony kolor wypełnienia. Użyj koloru z kanałem alfa, aby uzyskać półprzezroczystość. WebGPU wyznacza widoczność obiektów nieprzezroczystych dla każdej próbki i łączy geometrię półprzezroczystą za pomocą mieszania ważonego.

## Umieszczanie wykresów i adnotacji w scenie

`ThreeDAxes.frame()`, `ax.plot_surface(f)` oraz `ax.plot_parametric_curve(f)` tworzą obiekty dla tej samej sceny `Scene3D`. Użyj `ax.c2p([x, y, z])`, aby umieścić bryły we współrzędnych danych. Zobacz [wykresy 3D](charts/3d-plots.md), aby dowiedzieć się więcej o przejściach kamery, powierzchniach, liniach prądu i polach wektorowych.

Aby pionowa etykieta podążała za punktem w scenie, użyj `project3d(point, camera, depth=depth)` do obliczenia jej położenia 2D. Umieść etykietę bezpośrednio na płótnie, aby jej położenie było niezależne od kamery.

## Shadery siatki

Ustaw `opaque = true` w obiekcie `Mesh3D`, którego shader fragmentów lub wypełnienie zawsze zwraca w pełni nieprzezroczysty kolor, aby WebGPU mógł pominąć przebieg przezroczystości.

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

### Animowany ocean

GPU generuje trzy poziomy siatki o szerokości 289, 145 oraz 73 wierzchołków. Trójkąty łączą sąsiednie poziomy wzdłuż ich wspólnych krawędzi. Pasma fal zanikają w miarę jak ich długości fali zbliżają się do lokalnego rozstawu siatki lub pikseli. Łagodna, długa fala martwa leży u podstaw dwóch silniejszych pasm średniej skali oraz drobniejszej warstwy geometrycznych fal krótkich. Długa fala i fale główne wykorzystują ulepszony szum Perlina, natomiast fale wtórne i drobne zmarszczki korzystają z szumu simpleksowego. Zakrzywienie simpleksowe zmienia rozstaw i kierunek grzbietów. Shader wierzchołków przemieszcza siatkę i oblicza rozpraszanie podpowierzchniowe dla podświetlonych od tyłu grzbietów. Shader fragmentów używa tego samego pola falowego do wyznaczenia normalnej powierzchni, dodaje poszarpane grzywacze na wysokich grzbietach oraz wykorzystuje `FragmentContext.pixel_size` do filtrowania ośmiu oktaw zmarszczek simpleksowych. Niebo i odbicia Fresnela próbkują tę samą zdalnie wczytaną panoramę HDR.

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Źródło sceny](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Oktawy szumu w programie Blender](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
