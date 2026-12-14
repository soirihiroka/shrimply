# Scene3D

Inserisci oggetti 3D all’interno di un `Scene3D` per dare loro una videocamera condivisa e un depth buffer. Posiziona il livello risultante nell’area di lavoro con gli stessi controlli di layout e animazione di un Box.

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

`Transform3D` applica prima una scala uniforme, poi la rotazione su x/y/z e infine la traslazione. Usa un segnale per qualsiasi input della trasformazione. La videocamera accetta `azimuth`, `elevation`, `roll`, `target`, `zoom` e `focal_distance`. Abilita `perspective` per la proiezione prospettica.

## Geometria

| Usa | Per costruire |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Solidi a forma di parallelepipedo. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Solidi rotondi con raggio e risoluzione di campionamento configurabili. |
| `Line3D(start, end)`, `Dot3D(point)` | Un segmento cilindrico o un marcatore sferico in un punto nello spazio globale. |
| `Arrow3D(start, end)` | Una freccia con depth test e punta rivolta verso lo schermo. |
| `Mesh3D(points, triangles)` | Una mesh con indici dei triangoli a base zero. Ogni punto è `[x, y, z]` espresso in unità di lunghezza. |
| `SurfaceGrid(points, columns)` | Una superficie formata da righe di punti, con un numero fisso di colonne. |
| `Path3D`, `Scatter3D`, `Wireframe` | Tracciati in larghezza schermo, marcatori e spigoli delle mesh. |

I solidi e le mesh indicizzate sono ombreggiati per impostazione predefinita. Usa `smooth=true` su `Sphere`, `Torus` o `Dot3D` per interpolare l’illuminazione lungo la superficie. Un `Mesh3D` può fornire una direzione in `normals` per ciascun vertice. La demo centra una sfera con ombreggiatura morbida nell’apertura di un toro con ombreggiatura piatta. Anche il cubo ha ombreggiatura piatta. Passa `lit=false` per mantenere il colore di riempimento specificato. Usa un colore con canale alfa per la traslucenza. WebGPU risolve la visibilità opaca per campione e compone la geometria traslucida tramite weighted blending.

## Posizionare grafici e annotazioni in una scena

`ThreeDAxes.frame()`, `ax.plot_surface(f)` e `ax.plot_parametric_curve(f)` producono oggetti per lo stesso `Scene3D`. Usa `ax.c2p([x, y, z])` per posizionare i solidi alle coordinate dei dati. Consulta [Grafici 3D](charts/3d-plots.md) per transizioni della videocamera, superfici, linee di flusso e campi vettoriali.

Per far sì che un’etichetta verticale segua un punto nella scena, usa `project3d(point, camera, depth=depth)` per la sua posizione 2D. Posiziona un’etichetta direttamente nell’area di lavoro per mantenerne la posizione indipendente dalla videocamera.

## Mesh shader

Imposta `opaque = true` su un `Mesh3D` il cui fragment shader o riempimento produce sempre un colore completamente opaco, così WebGPU può saltare il passaggio della trasparenza.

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

### Oceano animato

La GPU genera tre livelli di mesh con 289, 145 e 73 vertici per lato. I triangoli collegano i livelli adiacenti lungo i bordi condivisi. Le bande d’onda si attenuano man mano che le loro lunghezze d’onda si avvicinano alla spaziatura locale della mesh o dei pixel. Un’onda lunga e dolce fa da base a due bande di scala intermedia più intense e a uno strato più fine di increspature geometriche. L’onda lunga e le onde primarie usano il rumore di Perlin migliorato, seguito dal rumore simplex per le onde secondarie e le increspature. Una distorsione simplex varia la spaziatura e la direzione delle creste. Il vertex shader sposta la mesh e calcola lo subsurface scattering per le creste in controluce. Il fragment shader usa lo stesso campo d’onda per la normale della superficie, aggiunge creste schiumose frastagliate sui picchi più alti e usa `FragmentContext.pixel_size` per filtrare otto ottave di increspature simplex. Il cielo e i riflessi di Fresnel campionano lo stesso panorama HDR caricato da remoto.

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Sorgente della scena](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Ottave di rumore di Blender](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
