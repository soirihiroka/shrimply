# 2D・3D シーン

`Scene2D` と `Scene3D` はアニメーション可能なカメラを通して要素や 3D オブジェクトをフレーミングし、水平な 2D コールアウトがワールド空間上の点を追跡できるように対応する投影ヘルパーを提供します。

| 次元 | コンテナ | カメラ | ワールド ↔ スクリーン投影 |
| --- | --- | --- | --- |
| **2D** | `Scene2D(camera=...)` | `Camera2D(target=[0pt, 0pt], zoom=1, rotation=0deg)` | `project2d(point, camera)` と `unproject2d(pos, camera)` |
| **3D** | `Scene3D(camera=..., depth=1)`（別名 `Plot3D`） | `Camera3D(azimuth, elevation, roll, target, zoom, perspective, focal_distance)` | `project3d(point, camera, depth=depth)` |

どちらのコンテナも通常の `Element` であり、サイズ指定やクリッピング（`overflow="hidden"`）、[`Box`](../layout.md) 内への配置が可能です。カメラの回転やズームで文字組みが歪まないよう、固定 HUD オーバーレイや水平ラベルはシーンコンテナの外側に配置してください。

## 2D シーンとカメラ

```ebi-scene
../scenes/camera.ebi
```

- `Camera2D(target=[x, y], zoom=1, rotation=0deg)` は `Scene2D` ビューポートの中央に `target` を配置します。`zoom` は正の値である必要があり、正の `rotation` はカメラを時計回りに回転させます（表示内容は反時計回りに回転します）。
- `project2d(point, camera)` は 2D ワールド座標の点をビュー中央基準のスクリーン座標に変換し（上の *Finish* のような水平ラベルに使用）、`unproject2d(position, camera)` はその逆変換を行います。どちらもリアクティブな `sig` 値を受け付けます。
- `Scene2D` の内外を問わず、ある 2D 要素を別の要素のレイアウト境界に直接追従させたい場合は [`Attach(...)`](../layout.md#attachments-and-layout-queries) を使用します。

## 3D シーンとジオメトリ

3D ソリッド、メッシュ、[3D プロット](../charts/3d-plots.md)を 1 つの `Scene3D` に配置すると、同じライブカメラと WebGPU 深度バッファを共有できます。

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

`Transform3D(object, scale=..., rotation=[rx, ry, rz], translation=[x, y, z])` は均一スケール、XYZ 回転、平行移動をこの順に適用します。どの入力にもシグナルを渡せます。

### ソリッド、プリミティブ、メッシュ

| コンストラクター | ジオメトリ |
| --- | --- |
| `Cube(size)`、`Prism([width, length, height])` | 直方体状のソリッド。 |
| `Sphere`、`Torus`、`Cylinder`、`Cone` | `radius` と `samples` を指定できる曲面ソリッド（`Sphere`、`Torus`、`Dot3D` で `smooth=true` とすると表面法線を補間します）。 |
| `Line3D(start, end)`、`Dot3D(point)`、`Arrow3D(start, end)` | 円柱状の線分、球形の点マーカー、スクリーン向きの先端を持つ深度テスト対応の矢印。 |
| `Mesh3D(points, triangles, normals=...)` | インデックス付き三角形メッシュ（長さ単位の `[x, y, z]` 頂点、0 始まりのインデックス 3 つ組、任意の頂点ごとの `normals`、任意の [GPU メッシュシェーダー](../graphics/shaders.md#3d-mesh-shaders)）。 |
| `SurfaceGrid(points, columns)` | 固定列数で行優先に並べた点群から構築するライブ頂点サーフェス。 |
| `Path3D`、`Scatter3D`、`Wireframe` | スクリーン幅の 3D ポリライン、点群、メッシュのエッジ。 |

ソリッドとメッシュはデフォルトでライティングされます。陰影なしのフラットカラーにするには `lit=false` を渡し、透過させるには半透明の `Color` を使用します。

### 3D プロット、ラベル、シェーダーの組み合わせ

- `ThreeDAxes` オブジェクト（`ax.frame()`、`ax.plot_surface(f)`、`ax.plot_parametric_curve(f)`）は `Scene3D` 内に直接マウントでき、`ax.c2p([x, y, z])` でデータ座標をワールド長さに変換できます。詳しくは[3D プロットと場](../charts/3d-plots.md)を参照してください。
- ラベルの `position` を `Scene3D` の外側で `project3d(world_point, camera, depth=depth)` にバインドすると、画面上で水平を保ったまま 3D 空間の点を追跡できます。
- [GPU シェーダー](../graphics/shaders.md#3d-mesh-shaders)も参照してください。
