# الرسوم ثلاثية الأبعاد

```ebi-demo-open
let ax = ThreeDAxes(x_range=[-3, 3, 1], y_range=[-3, 3, 1], z_range=[-2, 2, 1])
fn trajectory(t: Number): List<Number, 3> {
    return [t, 2 * sin(t), 1.5 * cos(2 * t)]
}
let trace = ax.plot_parametric_curve(trajectory, t_range=[-3, 3])
mut heading = -90deg
mut elevation = 90deg
mut depth = 0
sig camera = Camera3D(azimuth=heading, elevation=elevation)
<Scene3D camera={camera} depth={depth}>
    {ax.frame()}
    {trace}
</Scene3D>
<Animation flow="sequence">
    {wait(400ms)}
    <Animation flow="parallel">
        {animate(elevation, to=28deg, duration=1.8s, ease="smootherstep")}
        {animate(heading, to=-45deg, duration=1.8s, ease="smootherstep")}
        {animate(depth, to=1, duration=1.8s, ease="smootherstep")}
    </Animation>
    {animate(heading, to=180deg, duration=3s, ease="smootherstep")}
    <Animation flow="parallel">
        {animate(elevation, to=90deg, duration=2s, ease="smootherstep")}
        {animate(heading, to=270deg, duration=2s, ease="smootherstep")}
        {animate(depth, to=0, duration=2s, ease="smootherstep")}
    </Animation>
</Animation>
```

## الأسطح والسلاسل

| استخدم | لرسم |
| --- | --- |
| `ax.plot_surface(f)`, `ax.plot_parametric_surface(f)` | ارتفاع `z = f(x, y)` أو نقاط `[x, y, z]` تُرجعها `f(u, v)`. |
| `ax.plot_parametric_curve(f)`, `ax.plot_line_graph(points)`, `ax.scatter(points)` | منحنى أو نقاط في إحداثيات بيانات ثلاثية الأبعاد. |
| `SurfaceGrid`, `Wireframe`, `Path3D`, `Scatter3D`, `Arrow3D` | هندسة في إحداثيات العالم، مثل `[20pt, 30pt, 0pt]`. |

تتشارك السلاسل داخل `Scene3D` واحد كاميرته. حرّك الكاميرا أو `depth` أو
قائمة السلاسل باستخدام الإشارات. استخدم `SurfaceGrid` لسطح ذي رؤوس حية،
واضبط `perspective=true` للإسقاط المنظوري، واستخدم
`project3d(point, camera, depth=depth)` لإبقاء تسمية ثنائية الأبعاد قائمة ومرتبطة
بنقطة ثلاثية الأبعاد. راجع [Scene3D](../scene-3d.md) للاطلاع على الشبكات والمجسمات الصلبة.

يحوّل `ax.c2p([x, y, z])` إحداثيات البيانات إلى أطوال عالمية، ويجري
`ax.p2c(point)` التحويل العكسي.

## حقول التدفق وخطوط الانسياب

يكامل `ax.streamline` دالة استدعاء لحقل متجه ثلاثي الأبعاد انطلاقاً من نقطة بذرة،
ويتتبع `ax.streamlines(f, seeds=...)` عدة مسارات بتصميم مشترك. يحدد `dt`
خطوة التكامل، ويحدد `steps` عدد الخطوات، ويتحكم `stride` في
العينات التي تصبح نقاط ارتكاز للمنحنى. يحرّك `StreamlineFlash` أثراً على طول
مسار من التقدم `0` إلى `1` (يرسم `span=1` الأثر الكامل قبل المسح)،
ويأخذ `point_on_path3d` عينة موضع عالمي على طول المنحنى.

```ebi-demo-open
fn lorenz(x: Number, y: Number, z: Number): List<Number, 3> {
    return [10 * (y - x), x * (28 - z) - y, x * y - 8 * z / 3]
}

let ax = ThreeDAxes(x_range=[-32, 32, 8], y_range=[-40, 40, 10], z_range=[0, 52, 10],
    x_length=440pt, y_length=400pt, z_length=215pt)
let blue = Color("blue2")
let gold = Color("yellow2")
let left = ax.streamline(lorenz, seed=[10, 10, 10], dt=0.02, steps=1000, stride=2,
    fill=blue, stroke_width=1.2pt)
let right = ax.streamline(lorenz, seed=[10, 10, 10.001], dt=0.02, steps=1000, stride=2,
    fill=gold, stroke_width=1.2pt)

mut heading = -45deg
sig camera = Camera3D(azimuth=heading, elevation=19deg)

<Scene3D camera={camera}>
    {ax.frame(fill=Color("dark2"), stroke_width=0.8pt)}
    {left}{right}
    {Scatter3D([point_on_path3d(left, 1)], radius=2.4pt, fill=blue)}
    {Scatter3D([point_on_path3d(right, 1)], radius=2.4pt, fill=gold)}
</Scene3D>
animate(heading, to=315deg, duration=12s, ease="linear")
```

## الحقول المتجهة

يستخدم `ax.vector_field` توقيع دالة الاستدعاء نفسه لأخذ عينات من شبكة ورسم
أسهم توضح اتجاه التدفق. تقصر الأسهم بسلاسة قرب تباعد الشبكة؛ استخدم
`max_length` أو `vector_scale` للتحكم في أطوال الأسهم. استخدم
`Arrow3D(start, end)` لسهم فردي في إحداثيات العالم.

```ebi-demo-open
fn twist(x: Number, y: Number, z: Number): List<Number, 3> {
    let radius_squared = x * x + y * y
    return [-y, x, radius_squared / (1 + radius_squared)]
}

let ax = ThreeDAxes(x_range=[-2, 2, 2], y_range=[-2, 2, 2], z_range=[-2, 2, 2],
    x_length=150pt, y_length=150pt, z_length=150pt)
let field = ax.vector_field(twist, samples=2, vector_scale=0.38, fill=Color("blue2"))
let up = Arrow3D([0pt, 0pt, -74pt], [0pt, 0pt, 93pt], stroke_width=2pt, fill=Color("orange3"))
mut heading = -65deg
sig camera = Camera3D(azimuth=heading, elevation=28deg)
<Scene3D camera={camera}>{field}{up}</Scene3D>
animate(heading, to=295deg, duration=8s, ease="linear")
```
