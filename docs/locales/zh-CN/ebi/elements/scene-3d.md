# Scene3D

将 3D 对象放入 `Scene3D` 中，即可为它们提供共享的相机和深度缓冲区。你可以像控制 `Box` 一样，使用相同的布局和动画控制来定位画布中生成的图层。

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

`Transform3D` 会依次应用均匀缩放、x/y/z 轴旋转，然后是平移。任意变换输入均可使用信号。相机接受 `azimuth`、`elevation`、`roll`、`target`、`zoom` 和 `focal_distance` 参数。启用 `perspective` 可使用透视投影。

## 几何体

| 使用 | 构建内容 |
| --- | --- |
| `Cube(size)`、`Prism([width, length, height])` | 长方体形状的实体。 |
| `Sphere`、`Torus`、`Cylinder`、`Cone` | 可配置半径与采样分辨率的曲面/旋转体实体。 |
| `Line3D(start, end)`、`Dot3D(point)` | 圆柱体线段，或位于世界坐标点处的球形标记。 |
| `Arrow3D(start, end)` | 经过深度测试且箭头始终朝向屏幕的 3D 箭头。 |
| `Mesh3D(points, triangles)` | 使用从零开始的三角形索引构建的网格。每个点为长度单位下的 `[x, y, z]`。 |
| `SurfaceGrid(points, columns)` | 由固定列数的点阵行构建的曲面。 |
| `Path3D`、`Scatter3D`、`Wireframe` | 屏幕宽度的路径、散点标记和网格边线。 |

实体和索引网格默认带有明暗着色。在 `Sphere`、`Torus` 或 `Dot3D` 上使用 `smooth=true` 可在表面上插值光照。`Mesh3D` 可以在 `normals` 中为每个顶点提供一个法线方向。示例在平直着色的圆环开口中心放置了一个平滑着色的球体，立方体同样采用平直着色。传入 `lit=false` 可保持指定的填充颜色。使用带 Alpha 通道的颜色可实现半透明效果。WebGPU 会按采样解析不透明物体的可见性，并使用加权混合（weighted blending）合成半透明几何体。

## 在场景中放置图表与标注

`ThreeDAxes.frame()`、`ax.plot_surface(f)` 和 `ax.plot_parametric_curve(f)` 会生成用于同一 `Scene3D` 的对象。使用 `ax.c2p([x, y, z])` 可将实体放置在数据坐标位置。有关相机过渡、曲面、流线和向量场的内容，请参阅 [3D 图表](charts/3d-plots.md)。

若要使直立标签跟随场景中的某个点，请使用 `project3d(point, camera, depth=depth)` 计算其 2D 位置。将标签直接放置在画布中可使其位置独立于相机。

## 网格着色器

对于片元着色器或填充始终输出完全不透明颜色的 `Mesh3D`，请设置 `opaque = true`，以便 WebGPU 跳过其透明通道。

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

### 动态海洋

GPU 会生成横跨 289、145 和 73 个顶点的三层网格级别。三角形沿共享边缘连接相邻的网格级别。当波浪频带的波长接近局部网格间距或像素间距时，波浪会逐渐衰减。柔和的长涌浪之下叠加着两个更强的中尺度波段以及一层更细腻的几何碎浪。长涌浪和主波使用改进的 Perlin 噪波，次级波和碎浪则采用 Simplex 噪波。Simplex 扭曲（warp）会改变波峰的间距与方向。顶点着色器对网格进行位移，并为背光波峰计算次表面散射。片元着色器使用同一波场计算表面法线，在高波峰处添加破碎的白沫（whitecaps），并使用 `FragmentContext.pixel_size` 对八个倍频程的 Simplex 涟漪进行滤波。天空和菲涅耳（Fresnel）反射均采样自同一个远程加载的 HDR 全景图。

```ebi-scene
../scenes/mesh_shaders.ebi
```

[场景源码](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI，CC0 协议](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Blender 噪波倍频程](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
