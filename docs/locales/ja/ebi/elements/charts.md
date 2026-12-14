# チャート

グラフには `Axes()`、グリッドには `NumberPlane()` から始めます。同じ座標系を使って曲線、マーカー、ガイド、ラベルを配置できます。これらのビジュアル要素はすべて Ebi の要素であり、配置やアニメーションが可能です。

```ebi-demo-open
let ax = NumberPlane(x_range=[-6, 6, 2], y_range=[-2, 2, 1])
let amplitude = reflect(1)
fn wave(x: Number, phase: Number): Number {
    return amplitude * sin(x + phase)
}
mut phase = 0
<Plot axes={ax}>
    {ax.plot(wave, parameter=phase, fill=Color("blue2"))}
    {ax.scatter([[0, wave(0, phase)]], radius=4pt, fill=Color("orange3"))}
</Plot>
animate(phase, to=TAU, duration=3s, ease="linear")
```

**Amplitude** を変更すると、曲線とマーカーが連動して動くのを確認できます。これらは同じシグナルから座標を取得しているためです。`Plot` を移動すると、軸とすべての子要素が一緒に移動します。各系列は独立した要素としてマウントし、アニメーションさせることもできます。プロットは、別の `x_range` を指定しない限り x 軸の範囲を使用します。軸では範囲の 3 番目の値が目盛り間隔（tick step）になり、プロットのサンプリング範囲ではサンプリング間隔を制御します。`x_length` と `y_length` には、`320pt` のような Ebi の長さ単位を設定します。

## チャートガイド

- <span id="plot-functions-data-and-annotations"></span>[関数とデータ](charts/functions-and-data.md)では、軸、曲線、点、注釈について説明します。
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[分布](charts/distributions.md)では、ヒストグラム、密度推定、統計プロットについて説明します。
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[3D プロット](charts/3d-plots.md)では、3D 軌道、曲面、流れ場、ベクトル場について説明します。
