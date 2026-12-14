# Scene3D

3Dオブジェクトを `Scene3D` 内に配置すると、カメラと深度バッファーを共有できます。生成されたレイヤーは、Boxと同じレイアウトおよびアニメーション制御を使ってキャンバス内に配置できます。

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

`Transform3D` は均一スケール、x/y/z回転、平行移動の順に適用します。どの変換入力にもシグナルを使用できます。カメラは `azimuth`、`elevation`、`roll`、`target`、`zoom`、`focal_distance` を受け付けます。透視投影を使用するには `perspective` を有効にします。

## ジオメトリ

| 使用するもの | 作成するもの |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | 直方体の立体。 |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | 半径とサンプリング解像度を設定可能な丸みのある立体。 |
| `Line3D(start, end)`, `Dot3D(point)` | ワールド座標点における円柱状の線分または球状のマーカー。 |
| `Arrow3D(start, end)` | 画面側を向いた先端を持ち、深度テストされる矢印。 |
| `Mesh3D(points, triangles)` | 0始まりの三角形インデックスを持つメッシュ。各点は長さ単位での `[x, y, z]` です。 |
| `SurfaceGrid(points, columns)` | 列数が固定された、点列の行から成る曲面。 |
| `Path3D`, `Scatter3D`, `Wireframe` | 画面幅基準のパス、マーカー、およびメッシュのエッジ。 |

立体とインデックス付きメッシュはデフォルトでシェーディングされます。表面全体でライティングを補間するには、`Sphere`、`Torus`、または `Dot3D` で `smooth=true` を使用します。`Mesh3D` では、`normals` に各頂点ごとの向きを指定できます。デモでは、フラットシェーディングされたトーラスの開口部の中央にスムーズシェーディングされた球を配置しています。立方体もフラットシェーディングされています。指定した塗りつぶし色をそのまま維持するには `lit=false` を渡します。半透明にするにはアルファ付きの色を使用してください。WebGPUはサンプルごとに不透明な可視性を解決し、重み付きブレンディングを用いて半透明ジオメトリを合成します。

## シーン内にプロットと注釈を配置する

`ThreeDAxes.frame()`, `ax.plot_surface(f)`, および `ax.plot_parametric_curve(f)` は、同じ `Scene3D` 用のオブジェクトを生成します。データ座標に立体を配置するには `ax.c2p([x, y, z])` を使用します。カメラのトランジション、曲面、流線、ベクトル場については、[3Dプロット](charts/3d-plots.md)を参照してください。

正立したラベルをシーン内の点に追従させるには、その2D位置として `project3d(point, camera, depth=depth)` を使用します。カメラに依存しない位置に保つには、ラベルをキャンバスに直接配置してください。

## メッシュシェーダー

フラグメントシェーダーまたは塗りつぶしが常に完全に不透明な色を出力する `Mesh3D` には `opaque = true` を設定すると、WebGPUが透過パスをスキップできるようになります。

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

### アニメーションする海面

GPUは、一辺あたり289、145、73頂点の3つのメッシュレベルを生成します。隣接するレベル間は共有エッジに沿って三角形で接続されます。波の帯域は、その波長が局所的なメッシュ間隔またはピクセル間隔に近づくにつれてフェードします。穏やかな長いうねりの上に、2つのより強い中規模の波の帯域と、より細かい幾何学的な波立ち（チョップ）の層が重なっています。長いうねりと主波には改良パーリンノイズを使用し、副波と波立ちにはシンプレックスノイズを使用しています。シンプレックスワープによって波頭の間隔と向きが変化します。頂点シェーダーはメッシュを変位させ、逆光を受ける波頭のサブサーフェススキャタリングを計算します。フラグメントシェーダーは同じ波の場を使って表面法線を求め、高い波頭に砕ける白波を加え、`FragmentContext.pixel_size` を使って8オクターブのシンプレックスさざ波をフィルタリングします。空とフレネル反射は、同じリモート読み込みのHDRパノラマをサンプリングします。

```ebi-scene
../scenes/mesh_shaders.ebi
```

[シーンのソース](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI（CC0）](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Blenderのノイズオクターブ](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
