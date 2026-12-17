# Cenas 2D e 3D

`Scene2D` e `Scene3D` enquadram elementos ou objetos 3D por meio de uma câmera animável e expõem funções auxiliares de projeção correspondentes para que rótulos 2D verticais possam acompanhar pontos no espaço do mundo.

| Dimensão | Contêiner | Câmera | Projeção mundo ↔ tela |
| --- | --- | --- | --- |
| **2D** | `Scene2D(camera=...)` | `Camera2D(target=[0pt, 0pt], zoom=1, rotation=0deg)` | `project2d(point, camera)` e `unproject2d(pos, camera)` |
| **3D** | `Scene3D(camera=..., depth=1)` (alias `Plot3D`) | `Camera3D(azimuth, elevation, roll, target, zoom, perspective, focal_distance)` | `project3d(point, camera, depth=depth)` |

Ambos os contêineres são `Element`s comuns que você pode redimensionar, recortar (`overflow="hidden"`) e colocar dentro de um [`Box`](../layout.md). Mantenha sobreposições de HUD fixas e rótulos verticais fora do contêiner da cena para que a rotação e o zoom da câmera não distorçam sua tipografia.

## Cenas e câmeras 2D

```ebi-scene
../scenes/camera.ebi
```

- `Camera2D(target=[x, y], zoom=1, rotation=0deg)` centraliza `target` dentro da viewport de `Scene2D`. `zoom` deve permanecer positivo; uma `rotation` positiva gira a câmera no sentido horário (girando o conteúdo visível no sentido anti-horário).
- `project2d(point, camera)` mapeia um ponto 2D do mundo para coordenadas de tela relativas ao centro da visualização (para rótulos verticais como *Finish* acima), e `unproject2d(position, camera)` faz o mapeamento inverso. Ambos aceitam valores reativos `sig`.
- Dentro ou fora de uma `Scene2D`, use [`Attach(...)`](../layout.md#attachments-and-layout-queries) quando um elemento 2D precisar acompanhar diretamente os limites de layout de outro elemento.

## Cenas e geometria 3D

Coloque sólidos 3D, malhas e [gráficos 3D](../charts/3d-plots.md) dentro de uma mesma `Scene3D` para que compartilhem uma câmera ativa e um buffer de profundidade WebGPU:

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

`Transform3D(object, scale=..., rotation=[rx, ry, rz], translation=[x, y, z])` aplica escala uniforme, rotação XYZ e translação nessa ordem; qualquer entrada aceita um sinal.

### Sólidos, primitivas e malhas

| Construtor | Geometria |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Sólidos em forma de caixa. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Sólidos curvos com `radius` e `samples` configuráveis (`smooth=true` em `Sphere`, `Torus` ou `Dot3D` interpola as normais da superfície). |
| `Line3D(start, end)`, `Dot3D(point)`, `Arrow3D(start, end)` | Segmento cilíndrico, marcador de ponto esférico e seta com teste de profundidade e ponta voltada para a tela. |
| `Mesh3D(points, triangles, normals=...)` | Malha triangular indexada (pontos `[x, y, z]` em unidades de comprimento, triplas de índices baseadas em zero, `normals` opcionais por vértice e [shaders de malha em GPU](../graphics/shaders.md#3d-mesh-shaders) opcionais). |
| `SurfaceGrid(points, columns)` | Superfície de vértices dinâmicos construída a partir de pontos em ordem por linha com uma contagem fixa de colunas. |
| `Path3D`, `Scatter3D`, `Wireframe` | Polilinhas 3D com espessura de tela, nuvens de pontos e arestas de malha. |

Sólidos e malhas são iluminados por padrão; passe `lit=false` para uma cor plana sem iluminação ou use um `Color` translúcido para transparência.

### Combinando gráficos 3D, rótulos e shaders

- Objetos `ThreeDAxes` (`ax.frame()`, `ax.plot_surface(f)`, `ax.plot_parametric_curve(f)`) são montados diretamente dentro de `Scene3D`, e `ax.c2p([x, y, z])` converte coordenadas de dados em comprimentos do mundo; consulte [Gráficos e campos 3D](../charts/3d-plots.md).
- Vincule a `position` de um rótulo a `project3d(world_point, camera, depth=depth)` fora de `Scene3D` para que ele acompanhe o ponto 3D mantendo-se plano na tela.
- Consulte [Shaders de GPU](../graphics/shaders.md#3d-mesh-shaders).
