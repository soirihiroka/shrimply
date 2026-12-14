# תרשימים תלת-ממדיים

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

## משטחים וסדרות

| שימוש | לציור |
| --- | --- |
| `ax.plot_surface(f)`, `ax.plot_parametric_surface(f)` | גובה `z = f(x, y)` או נקודות `[x, y, z]` המוחזרות מ-`f(u, v)`. |
| `ax.plot_parametric_curve(f)`, `ax.plot_line_graph(points)`, `ax.scatter(points)` | עקומה או נקודות בקואורדינטות נתונים תלת-ממדיות. |
| `SurfaceGrid`, `Wireframe`, `Path3D`, `Scatter3D`, `Arrow3D` | גאומטריה בקואורדינטות עולם, כגון `[20pt, 30pt, 0pt]`. |

סדרות בתוך אותה `Scene3D` חולקות את המצלמה שלה. הנפישו את המצלמה, את `depth`
או את רשימת הסדרות באמצעות אותות. השתמשו ב-`SurfaceGrid` עבור משטח עם קודקודים
דינמיים, הגדירו `perspective=true` להיטל פרספקטיבי, והשתמשו ב-`project3d(point, camera, depth=depth)`
כדי לשמור תווית דו-ממדית זקופה מוצמדת לנקודה תלת-ממדית. ראו
[Scene3D](../scene-3d.md) עבור רשתות וגופים.

`ax.c2p([x, y, z])` ממיר קואורדינטות נתונים לאורכים במרחב העולם, ו-`ax.p2c(point)`
ממיר בחזרה.

## שדות זרימה וקווי זרימה

`ax.streamline` מבצע אינטגרציה של פונקציית שדה וקטורי תלת-ממדי מנקודת התחלה
(seed), ו-`ax.streamlines(f, seeds=...)` משרטט מספר מסלולים עם עיצוב משותף.
`dt` קובע את צעד האינטגרציה, `steps` קובע את מספר הצעדים, ו-`stride` שולט
באילו דגימות הופכות לנקודות עוגן בעקומה. `StreamlineFlash` מנפיש עקבה לאורך
נתיב מהתקדמות `0` עד `1` (`span=1` מצייר את כל העקבה לפני מחיקתה),
ו-`point_on_path3d` דוגם מיקום במרחב העולם לאורך העקומה.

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

## שדות וקטוריים

`ax.vector_field` משתמש באותה חתימת callback כדי לדגום סריג ולצייר חצים
המציגים את כיוון הזרימה. החצים מתקצרים באופן חלק בסמוך למרווח הסריג; השתמשו
ב-`max_length` או ב-`vector_scale` כדי לשלוט באורכי החצים. השתמשו ב-`Arrow3D(start, end)`
עבור חץ בודד בקואורדינטות עולם.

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
