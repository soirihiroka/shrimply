# Scene3D

將 3D 物件放入 `Scene3D` 中，即可為它們提供共用的攝影機與深度緩衝區。在畫布中定位產生的圖層時，可使用與 Box 相同的版面配置與動畫控制項。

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

`Transform3D` 會依序套用等比縮放、x/y/z 軸旋轉，最後進行平移。任何變形輸入皆可使用訊號。攝影機支援 `azimuth`、`elevation`、`roll`、`target`、`zoom` 與 `focal_distance`。啟用 `perspective` 即可使用透視投影。

## 幾何體

| 使用 | 建立內容 |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | 盒狀立體幾何。 |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | 可設定半徑與取樣解析度的圓形立體幾何。 |
| `Line3D(start, end)`, `Dot3D(point)` | 圓柱狀線段，或位於世界座標點上的球形標記。 |
| `Arrow3D(start, end)` | 經過深度測試且箭頭面向螢幕的箭頭。 |
| `Mesh3D(points, triangles)` | 採用以零為起始的三角形索引之網格。每個點位皆為以長度為單位的 `[x, y, z]`。 |
| `SurfaceGrid(points, columns)` | 由具有固定欄數的點位列組成的曲面。 |
| `Path3D`, `Scatter3D`, `Wireframe` | 螢幕寬度的路徑、標記與網格邊線。 |

立體幾何與索引網格預設會進行著色。在 `Sphere`、`Torus` 或 `Dot3D` 上使用 `smooth=true`，可於曲面間內插光照。`Mesh3D` 可在 `normals` 中為每個頂點提供一個方向。此示範將一顆平滑著色的球體置中於平面著色環面的開口中，立方體同樣採用平面著色。傳入 `lit=false` 可保留指定的填滿顏色。使用帶有 Alpha 值的顏色可呈現半透明效果。WebGPU 會針對每個取樣點解析不透明物件的可見性，並使用加權混合（weighted blending）合成半透明幾何體。

## 在場景中放置圖表與註解

`ThreeDAxes.frame()`、`ax.plot_surface(f)` 與 `ax.plot_parametric_curve(f)` 會為同一個 `Scene3D` 產生物件。使用 `ax.c2p([x, y, z])` 可將立體幾何放置在資料座標上。如需攝影機轉場、曲面、流線與向量場的說明，請參閱 [3D 圖表](charts/3d-plots.md)。

若要讓直立標籤跟隨場景中的某個點位，請使用 `project3d(point, camera, depth=depth)` 取得其 2D 位置。將標籤直接放置於畫布中，則可使其位置不受攝影機影響。

## 網格著色器

當 `Mesh3D` 的片段著色器或填滿顏色始終輸出完全不透明的顏色時，請設定 `opaque = true`，讓 WebGPU 得以略過透明通道。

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

### 動態海洋

GPU 會產生寬度分別為 289、145 與 73 個頂點的三個網格層級。
相鄰層級之間沿著共用邊緣以三角形連接。當波浪波長接近區域網格或像素間距時，該波段會隨之淡出。
平緩的長湧浪位於兩組較強的中尺度波段以及更精細的幾何碎浪層下方。長湧浪與主波浪採用改良式 Perlin 雜訊，次波浪與碎浪則採用 simplex 雜訊；另有 simplex 扭曲負責變化波峰的間距與方向。頂點著色器會位移網格並計算逆光波峰的次表面散射。片段著色器則使用相同的波場計算表面法線、在高波峰加上破碎白浪，並利用 `FragmentContext.pixel_size` 過濾八個倍頻程的 simplex 漣漪。
天空與菲涅耳（Fresnel）反射則取樣自同一張遠端載入的 HDR 全景圖。

```ebi-scene
../scenes/mesh_shaders.ebi
```

[場景原始碼](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI，CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Blender 雜訊倍頻程](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
