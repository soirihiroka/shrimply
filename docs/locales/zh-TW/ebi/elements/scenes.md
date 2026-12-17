# 2D 與 3D 場景

`Scene2D` 與 `Scene3D` 會透過可製作動畫的攝影機框取元件或 3D 物件，並提供對應的投影輔助函式，讓保持直立的 2D 標註得以追蹤世界空間中的點。

| 維度 | 容器 | 攝影機 | 世界 ↔ 螢幕投影 |
| --- | --- | --- | --- |
| **2D** | `Scene2D(camera=...)` | `Camera2D(target=[0pt, 0pt], zoom=1, rotation=0deg)` | `project2d(point, camera)` 與 `unproject2d(pos, camera)` |
| **3D** | `Scene3D(camera=..., depth=1)`（別名 `Plot3D`） | `Camera3D(azimuth, elevation, roll, target, zoom, perspective, focal_distance)` | `project3d(point, camera, depth=depth)` |

兩種容器皆為一般 `Element`，您可調整其大小、裁切（`overflow="hidden"`）並放入 [`Box`](../layout.md) 中。請將固定 HUD 疊層與直立標籤放在場景容器外部，避免攝影機旋轉與縮放造成字體排版變形。

## 2D 場景與攝影機

```ebi-scene
../scenes/camera.ebi
```

- `Camera2D(target=[x, y], zoom=1, rotation=0deg)` 會將 `target` 置中於 `Scene2D` 檢視區中。`zoom` 必須維持為正值；正值 `rotation` 會順時針旋轉攝影機（使可見內容逆時針旋轉）。
- `project2d(point, camera)` 會將 2D 世界座標點映射為相對於檢視中心的螢幕座標（適合上方 *Finish* 這類直立標籤），而 `unproject2d(position, camera)` 則會反向映射。兩者皆接受響應式 `sig` 值。
- 無論位於 `Scene2D` 內部或外部，當某個 2D 元件需要直接跟隨另一個元件的版面配置邊界時，請使用 [`Attach(...)`](../layout.md#attachments-and-layout-queries)。

## 3D 場景與幾何體

將 3D 立體圖形、網格與 [3D 圖表](../charts/3d-plots.md)放在同一個 `Scene3D` 中，讓它們共用即時攝影機與 WebGPU 深度緩衝區：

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

`Transform3D(object, scale=..., rotation=[rx, ry, rz], translation=[x, y, z])` 會依序套用等比例縮放、XYZ 旋轉與平移；任一輸入皆可接受訊號。

### 立體圖形、基本幾何與網格

| 建構函式 | 幾何體 |
| --- | --- |
| `Cube(size)`、`Prism([width, length, height])` | 盒狀立體圖形。 |
| `Sphere`、`Torus`、`Cylinder`、`Cone` | 可設定 `radius` 與 `samples` 的曲面立體圖形（在 `Sphere`、`Torus` 或 `Dot3D` 上設定 `smooth=true` 會內插表面法線）。 |
| `Line3D(start, end)`、`Dot3D(point)`、`Arrow3D(start, end)` | 圓柱形線段、球形點標記，以及支援深度測試且箭頭朝向螢幕的箭頭。 |
| `Mesh3D(points, triangles, normals=...)` | 索引三角形網格（以長度單位表示的 `[x, y, z]` 點、以零為基底的索引三元組、選用的逐頂點 `normals`，以及選用的 [GPU 網格著色器](../graphics/shaders.md#3d-mesh-shaders)）。 |
| `SurfaceGrid(points, columns)` | 由列優先排列且欄數固定的點建構而成的即時頂點曲面。 |
| `Path3D`、`Scatter3D`、`Wireframe` | 螢幕寬度的 3D 折線、點雲與網格邊線。 |

立體圖形與網格預設皆受光照影響；傳入 `lit=false` 可使用無光照平面色彩，或使用半透明 `Color` 來呈現透明效果。

### 結合 3D 圖表、標籤與著色器

- `ThreeDAxes` 物件（`ax.frame()`、`ax.plot_surface(f)`、`ax.plot_parametric_curve(f)`）可直接掛載於 `Scene3D` 內，而 `ax.c2p([x, y, z])` 會將資料座標轉換為世界長度；請參閱 [3D 圖表與場](../charts/3d-plots.md)。
- 在 `Scene3D` 外部將標籤的 `position` 繫結至 `project3d(world_point, camera, depth=depth)`，使其在螢幕上保持平面直立的同時追蹤該 3D 點。
- 請參閱 [GPU 著色器](../graphics/shaders.md#3d-mesh-shaders)。
