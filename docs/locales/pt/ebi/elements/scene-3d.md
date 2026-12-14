# Scene3D

Posicione objetos 3D dentro de uma `Scene3D` para dar a eles uma câmera e um buffer de profundidade compartilhados. Posicione a camada resultante na tela com os mesmos controles de layout e animação de uma Box.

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

`Transform3D` aplica escala uniforme, rotação em x/y/z e, em seguida, translação. Use um sinal para qualquer entrada de transformação. A câmera aceita `azimuth`, `elevation`, `roll`, `target`, `zoom` e `focal_distance`. Habilite `perspective` para projeção em perspectiva.

## Geometria

| Use | Para construir |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Sólidos em forma de caixa. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Sólidos redondos com raio e resolução de amostragem configuráveis. |
| `Line3D(start, end)`, `Dot3D(point)` | Um segmento cilíndrico ou um marcador esférico em um ponto do mundo. |
| `Arrow3D(start, end)` | Uma seta com teste de profundidade e ponta voltada para a tela. |
| `Mesh3D(points, triangles)` | Uma malha com índices de triângulos baseados em zero. Cada ponto é `[x, y, z]` em comprimentos. |
| `SurfaceGrid(points, columns)` | Uma superfície a partir de linhas de pontos, com um número fixo de colunas. |
| `Path3D`, `Scatter3D`, `Wireframe` | Caminhos com largura de tela, marcadores e arestas de malha. |

Sólidos e malhas indexadas têm sombreamento por padrão. Use `smooth=true` em `Sphere`, `Torus` ou `Dot3D` para interpolar a iluminação pela superfície. Uma `Mesh3D` pode fornecer uma direção em `normals` para cada vértice. A demonstração centraliza uma esfera com sombreamento suave na abertura de um toro com sombreamento plano. O cubo também tem sombreamento plano. Passe `lit=false` para manter a cor de preenchimento especificada. Use uma cor com alfa para translucidez. O WebGPU resolve a visibilidade opaca por amostra e compõe a geometria translúcida usando mesclagem ponderada (weighted blending).

## Posicionar gráficos e anotações em uma cena

`ThreeDAxes.frame()`, `ax.plot_surface(f)` e `ax.plot_parametric_curve(f)` produzem objetos para a mesma `Scene3D`. Use `ax.c2p([x, y, z])` para posicionar sólidos em coordenadas de dados. Consulte [gráficos 3D](charts/3d-plots.md) para transições de câmera, superfícies, linhas de fluxo e campos vetoriais.

Para fazer um rótulo vertical acompanhar um ponto na cena, use `project3d(point, camera, depth=depth)` para sua posição 2D. Posicione um rótulo diretamente na tela para manter sua posição independente da câmera.

## Shaders de malha

Defina `opaque = true` em uma `Mesh3D` cujo shader de fragmento ou preenchimento sempre produza uma
cor totalmente opaca, para que o WebGPU possa pular a passagem de transparência.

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

### Oceano animado

A GPU gera três níveis de malha com 289, 145 e 73 vértices de largura.
Triângulos conectam níveis vizinhos ao longo de suas arestas compartilhadas. As bandas de onda se atenuam
à medida que seus comprimentos de onda se aproximam do espaçamento local da malha ou dos pixels.
Uma ondulação longa e suave serve de base para duas bandas de escala intermediária
mais fortes e uma camada mais fina de marola geométrica. A ondulação longa e
as ondas principais usam ruído de Perlin aprimorado, seguidas por ruído simplex para as
ondas secundárias e a marola. Uma distorção simplex varia o espaçamento e a direção das
cristas. O shader de vértice desloca a malha e calcula o espalhamento
subsuperficial para cristas iluminadas por trás. O shader de fragmento usa o mesmo campo de ondas
para a normal da superfície, adiciona espuma quebrada nas cristas altas e usa
`FragmentContext.pixel_size` para filtrar oito oitavas de ondulações simplex.
O céu e os reflexos de Fresnel amostram o mesmo panorama HDR carregado remotamente.

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Código da cena](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Oitavas de ruído do Blender](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
