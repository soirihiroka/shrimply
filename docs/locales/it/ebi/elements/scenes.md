# Scene 2D e 3D

`Scene2D` e `Scene3D` inquadrano elementi o oggetti 3D attraverso una fotocamera animabile ed espongono funzioni di proiezione corrispondenti affinché etichette 2D dritte possano seguire punti nello spazio mondo.

| Dimensione | Contenitore | Fotocamera | Proiezione mondo ↔ schermo |
| --- | --- | --- | --- |
| **2D** | `Scene2D(camera=...)` | `Camera2D(target=[0pt, 0pt], zoom=1, rotation=0deg)` | `project2d(point, camera)` e `unproject2d(pos, camera)` |
| **3D** | `Scene3D(camera=..., depth=1)` (alias `Plot3D`) | `Camera3D(azimuth, elevation, roll, target, zoom, perspective, focal_distance)` | `project3d(point, camera, depth=depth)` |

Entrambi i contenitori sono normali `Element` che puoi dimensionare, ritagliare (`overflow="hidden"`) e posizionare all'interno di un [`Box`](../layout.md). Mantieni gli overlay HUD fissi e le etichette dritte fuori dal contenitore della scena affinché la rotazione e lo zoom della fotocamera non ne distorcano la tipografia.

## Scene e fotocamere 2D

```ebi-scene
../scenes/camera.ebi
```

- `Camera2D(target=[x, y], zoom=1, rotation=0deg)` centra `target` nella viewport di `Scene2D`. `zoom` deve rimanere positivo; una `rotation` positiva ruota la fotocamera in senso orario (ruotando il contenuto visibile in senso antiorario).
- `project2d(point, camera)` mappa un punto mondo 2D in coordinate schermo relative al centro della vista (per etichette dritte come *Finish* sopra) e `unproject2d(position, camera)` esegue l'operazione inversa. Entrambe accettano valori `sig` reattivi.
- Dentro o fuori un `Scene2D`, usa [`Attach(...)`](../layout.md#attachments-and-layout-queries) quando un elemento 2D deve seguire direttamente i limiti di layout di un altro elemento.

## Scene e geometria 3D

Posiziona solidi 3D, mesh e [grafici 3D](../charts/3d-plots.md) dentro un unico `Scene3D` affinché condividano una fotocamera attiva e un depth buffer WebGPU:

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

`Transform3D(object, scale=..., rotation=[rx, ry, rz], translation=[x, y, z])` applica scala uniforme, rotazione XYZ e traslazione in quest'ordine; ogni ingresso accetta un segnale.

### Solidi, primitive e mesh

| Costruttore | Geometria |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Solidi a forma di parallelepipedo. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Solidi curvi con `radius` e `samples` configurabili (`smooth=true` su `Sphere`, `Torus` o `Dot3D` interpola le normali di superficie). |
| `Line3D(start, end)`, `Dot3D(point)`, `Arrow3D(start, end)` | Segmento cilindrico, marcatore puntuale sferico e freccia con test di profondità e punta rivolta verso lo schermo. |
| `Mesh3D(points, triangles, normals=...)` | Mesh triangolare indicizzata (punti `[x, y, z]` in unità di lunghezza, terne di indici a base zero, `normals` opzionali per vertice e [mesh shader GPU](../graphics/shaders.md#3d-mesh-shaders) opzionali). |
| `SurfaceGrid(points, columns)` | Superficie a vertici dinamici costruita da punti ordinati per righe con un numero fisso di colonne. |
| `Path3D`, `Scatter3D`, `Wireframe` | Polilinee 3D con spessore in spazio schermo, nuvole di punti e spigoli di mesh. |

Solidi e mesh sono illuminati per impostazione predefinita; passa `lit=false` per un colore piatto non illuminato, oppure usa un `Color` traslucido per la trasparenza.

### Combinare grafici 3D, etichette e shader

- Gli oggetti `ThreeDAxes` (`ax.frame()`, `ax.plot_surface(f)`, `ax.plot_parametric_curve(f)`) si montano direttamente dentro `Scene3D`, e `ax.c2p([x, y, z])` converte le coordinate dei dati in lunghezze mondo; consulta [Grafici e campi 3D](../charts/3d-plots.md).
- Associa la `position` di un'etichetta a `project3d(world_point, camera, depth=depth)` fuori da `Scene3D` in modo che segua il punto 3D restando piana sullo schermo.
- Consulta [Shader GPU](../graphics/shaders.md#3d-mesh-shaders).
