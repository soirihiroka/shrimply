# Escenas 2D y 3D

`Scene2D` y `Scene3D` encuadran elementos u objetos 3D a través de una cámara animable y exponen funciones de proyección equivalentes para que los rótulos 2D verticales puedan seguir puntos del espacio del mundo.

| Dimensión | Contenedor | Cámara | Proyección mundo ↔ pantalla |
| --- | --- | --- | --- |
| **2D** | `Scene2D(camera=...)` | `Camera2D(target=[0pt, 0pt], zoom=1, rotation=0deg)` | `project2d(point, camera)` y `unproject2d(pos, camera)` |
| **3D** | `Scene3D(camera=..., depth=1)` (alias `Plot3D`) | `Camera3D(azimuth, elevation, roll, target, zoom, perspective, focal_distance)` | `project3d(point, camera, depth=depth)` |

Ambos contenedores son `Element` normales que puedes dimensionar, recortar (`overflow="hidden"`) y colocar dentro de un [`Box`](../layout.md). Mantén las superposiciones HUD fijas y las etiquetas verticales fuera del contenedor de la escena para que la rotación y el zoom de la cámara no distorsionen su tipografía.

## Escenas y cámaras 2D

```ebi-scene
../scenes/camera.ebi
```

- `Camera2D(target=[x, y], zoom=1, rotation=0deg)` centra `target` dentro del viewport de `Scene2D`. `zoom` debe permanecer positivo; un valor positivo de `rotation` gira la cámara en sentido horario (rotando el contenido visible en sentido antihorario).
- `project2d(point, camera)` proyecta un punto del mundo 2D a coordenadas de pantalla relativas al centro de la vista (para etiquetas verticales como *Finish* arriba), y `unproject2d(position, camera)` realiza la conversión inversa. Ambas aceptan valores reactivos `sig`.
- Dentro o fuera de un `Scene2D`, usa [`Attach(...)`](../layout.md#attachments-and-layout-queries) cuando un elemento 2D deba seguir directamente los límites de disposición de otro elemento.

## Escenas y geometría 3D

Coloca sólidos 3D, mallas y [gráficos 3D](../charts/3d-plots.md) dentro de un mismo `Scene3D` para que compartan una cámara activa y un búfer de profundidad de WebGPU:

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

`Transform3D(object, scale=..., rotation=[rx, ry, rz], translation=[x, y, z])` aplica escala uniforme, rotación XYZ y traslación en ese orden; cualquier entrada acepta una señal.

### Sólidos, primitivas y mallas

| Constructor | Geometría |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Sólidos con forma de caja. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Sólidos curvos con `radius` y `samples` configurables (`smooth=true` en `Sphere`, `Torus` o `Dot3D` interpola las normales de superficie). |
| `Line3D(start, end)`, `Dot3D(point)`, `Arrow3D(start, end)` | Segmento cilíndrico, marcador puntual esférico y flecha con prueba de profundidad y punta orientada hacia la pantalla. |
| `Mesh3D(points, triangles, normals=...)` | Malla triangular indexada (puntos `[x, y, z]` en longitudes, ternas de índices con base cero, `normals` opcionales por vértice y [shaders de malla en GPU](../graphics/shaders.md#3d-mesh-shaders) opcionales). |
| `SurfaceGrid(points, columns)` | Superficie de vértices vivos construida a partir de puntos en orden por filas con un número fijo de columnas. |
| `Path3D`, `Scatter3D`, `Wireframe` | Polilíneas 3D con grosor en espacio de pantalla, nubes de puntos y aristas de malla. |

Los sólidos y las mallas están iluminados por defecto; pasa `lit=false` para un color plano sin iluminación, o usa un `Color` translúcido para obtener transparencia.

### Combinar gráficos 3D, etiquetas y shaders

- Los objetos `ThreeDAxes` (`ax.frame()`, `ax.plot_surface(f)`, `ax.plot_parametric_curve(f)`) se montan directamente dentro de `Scene3D`, y `ax.c2p([x, y, z])` convierte coordenadas de datos a longitudes del mundo; consulta [Gráficos y campos 3D](../charts/3d-plots.md).
- Vincula la `position` de una etiqueta a `project3d(world_point, camera, depth=depth)` fuera de `Scene3D` para que siga al punto 3D manteniéndose plana en pantalla.
- Consulta [Shaders de GPU](../graphics/shaders.md#3d-mesh-shaders).
