# Scene3D

Coloca objetos 3D dentro de un `Scene3D` para darles una cámara y un búfer de profundidad compartidos. Posiciona la capa resultante en el lienzo con los mismos controles de diseño y animación que un Box.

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

`Transform3D` aplica escala uniforme, rotación x/y/z y luego traslación. Usa una señal para cualquier entrada de transformación. La cámara acepta `azimuth`, `elevation`, `roll`, `target`, `zoom` y `focal_distance`. Habilita `perspective` para proyección en perspectiva.

## Geometría

| Usa | Para construir |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Sólidos con forma de caja. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Sólidos redondos con radio y resolución de muestreo configurables. |
| `Line3D(start, end)`, `Dot3D(point)` | Un segmento cilíndrico o un marcador esférico en un punto del mundo. |
| `Arrow3D(start, end)` | Una flecha con prueba de profundidad y una punta orientada hacia la pantalla. |
| `Mesh3D(points, triangles)` | Una malla con índices de triángulos basados en cero. Cada punto es `[x, y, z]` en longitudes. |
| `SurfaceGrid(points, columns)` | Una superficie a partir de filas de puntos, con un número fijo de columnas. |
| `Path3D`, `Scatter3D`, `Wireframe` | Trazados con ancho en pantalla, marcadores y aristas de malla. |

Los sólidos y las mallas indexadas están sombreados de forma predeterminada. Usa `smooth=true` en `Sphere`, `Torus` o `Dot3D` para interpolar la iluminación a través de la superficie. Un `Mesh3D` puede proporcionar una dirección en `normals` para cada vértice. La demostración centra una esfera de sombreado suave en la abertura de un toro de sombreado plano. El cubo también tiene sombreado plano. Pasa `lit=false` para conservar el color de relleno especificado. Usa un color con alfa para la translucidez. WebGPU resuelve la visibilidad opaca por muestra y compone la geometría translúcida mediante mezcla ponderada.

## Colocar gráficos y anotaciones en una escena

`ThreeDAxes.frame()`, `ax.plot_surface(f)` y `ax.plot_parametric_curve(f)` producen objetos para el mismo `Scene3D`. Usa `ax.c2p([x, y, z])` para colocar sólidos en coordenadas de datos. Consulta [gráficos 3D](charts/3d-plots.md) para ver transiciones de cámara, superficies, líneas de corriente y campos vectoriales.

Para hacer que una etiqueta vertical siga un punto en la escena, usa `project3d(point, camera, depth=depth)` para su posición 2D. Coloca una etiqueta directamente en el lienzo para mantener su posición independiente de la cámara.

## Shaders de malla

Establece `opaque = true` en un `Mesh3D` cuyo shader de fragmentos o relleno siempre genere
un color totalmente opaco para que WebGPU pueda omitir su pasada de transparencia.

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

### Océano animado

La GPU genera tres niveles de malla con 289, 145 y 73 vértices de ancho.
Los triángulos conectan niveles adyacentes a lo largo de sus bordes compartidos. Las bandas de olas se atenúan
a medida que sus longitudes de onda se acercan al espaciado local de la malla o de los píxeles.
Un oleaje largo y suave subyace a dos bandas más intensas
de escala media y a una capa más fina de picado geométrico. El oleaje largo y
las olas primarias usan ruido de Perlin mejorado, seguido de ruido simplex para las
olas secundarias y el picado. Una deformación simplex varía el espaciado y la dirección de
las crestas. El shader de vértices desplaza la malla y calcula la dispersión
subsuperficial para las crestas iluminadas a contraluz. El shader de fragmentos usa el mismo campo de olas
para la normal de la superficie, añade crestas blancas espumosas en las olas altas y usa
`FragmentContext.pixel_size` para filtrar ocho octavas de ondas simplex.
El cielo y las reflexiones de Fresnel muestrean el mismo panorama HDR cargado de forma remota.

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Código fuente de la escena](../scenes/mesh_shaders.ebi) ·
[HDRI Kloppenheim 06 (Pure Sky), CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Octavas de ruido en Blender](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
