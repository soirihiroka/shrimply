# 2D 与 3D 场景

`Scene2D` 和 `Scene3D` 通过可动画摄像机对元素或 3D 对象进行取景，并提供对应的投影辅助函数，使保持正向直立的 2D 标注能够追踪世界空间中的点。

| 维度 | 容器 | 摄像机 | 世界 ↔ 屏幕投影 |
| --- | --- | --- | --- |
| **2D** | `Scene2D(camera=...)` | `Camera2D(target=[0pt, 0pt], zoom=1, rotation=0deg)` | `project2d(point, camera)` 与 `unproject2d(pos, camera)` |
| **3D** | `Scene3D(camera=..., depth=1)`（别名 `Plot3D`） | `Camera3D(azimuth, elevation, roll, target, zoom, perspective, focal_distance)` | `project3d(point, camera, depth=depth)` |

两个容器都是普通的 `Element`，可以设置尺寸、裁剪（`overflow="hidden"`）并放入 [`Box`](../layout.md) 中。请将固定的 HUD 叠加层和直立标签放在场景容器之外，以免摄像机旋转和缩放导致文字排版变形。

## 2D 场景与摄像机

```ebi-scene
../scenes/camera.ebi
```

- `Camera2D(target=[x, y], zoom=1, rotation=0deg)` 会将 `target` 居中显示在 `Scene2D` 视口中。`zoom` 必须保持为正值；正的 `rotation` 会顺时针旋转摄像机（使可见内容逆时针旋转）。
- `project2d(point, camera)` 将 2D 世界坐标点映射为相对于视图中心的屏幕坐标（适用于上例中 *Finish* 这样的直立标签），`unproject2d(position, camera)` 则执行反向映射。两者都接受响应式 `sig` 值。
- 无论是在 `Scene2D` 内部还是外部，当某个 2D 元素需要直接跟随另一个元素的布局边界时，请使用 [`Attach(...)`](../layout.md#attachments-and-layout-queries)。

## 3D 场景与几何体

将 3D 几何体、网格与 [3D 图表](../charts/3d-plots.md)放在同一个 `Scene3D` 中，使它们共享实时摄像机与 WebGPU 深度缓冲区：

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

`Transform3D(object, scale=..., rotation=[rx, ry, rz], translation=[x, y, z])` 按均匀缩放、XYZ 旋转、平移的顺序依次应用变换；任意输入均可接受信号。

### 几何体、图元与网格

| 构造函数 | 几何体 |
| --- | --- |
| `Cube(size)`、`Prism([width, length, height])` | 盒状立体几何体。 |
| `Sphere`、`Torus`、`Cylinder`、`Cone` | 可配置 `radius` 与 `samples` 的曲面几何体（在 `Sphere`、`Torus` 或 `Dot3D` 上设置 `smooth=true` 可对表面法线进行插值）。 |
| `Line3D(start, end)`、`Dot3D(point)`、`Arrow3D(start, end)` | 圆柱线段、球形点标记以及带深度测试且箭头朝向屏幕的箭头。 |
| `Mesh3D(points, triangles, normals=...)` | 索引三角形网格（以长度单位表示的 `[x, y, z]` 顶点、从零开始的索引三元组、可选的逐顶点 `normals`，以及可选的 [GPU 网格着色器](../graphics/shaders.md#3d-mesh-shaders)）。 |
| `SurfaceGrid(points, columns)` | 根据按行优先排列且具有固定列数的点构建的实时顶点曲面。 |
| `Path3D`、`Scatter3D`、`Wireframe` | 屏幕宽度的 3D 折线、点云与网格边线。 |

几何体与网格默认启用光照；传入 `lit=false` 可呈现无光照纯色，使用半透明 `Color` 则可实现透明效果。

### 组合 3D 图表、标签与着色器

- `ThreeDAxes` 对象（`ax.frame()`、`ax.plot_surface(f)`、`ax.plot_parametric_curve(f)`）可直接挂载在 `Scene3D` 中，`ax.c2p([x, y, z])` 可将数据坐标转换为世界长度；请参阅 [3D 图表与场](../charts/3d-plots.md)。
- 在 `Scene3D` 外部将标签的 `position` 绑定到 `project3d(world_point, camera, depth=depth)`，即可在屏幕上保持平面直立的同时追踪该 3D 点。
- 另请参阅 [GPU 着色器](../graphics/shaders.md#3d-mesh-shaders)。
