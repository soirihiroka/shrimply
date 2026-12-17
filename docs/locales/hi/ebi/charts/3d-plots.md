# 3D प्लॉट्स

[`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry) के भीतर `ThreeDAxes` पर
3D कर्व, सतहें, स्ट्रीमलाइंस और वेक्टर फ़ील्ड प्लॉट करें। `depth` को `0` से `1` तक
एनिमेट करने से सपाट शीर्ष दृश्य और पूर्ण 3D प्रोजेक्शन के बीच सहज संक्रमण होता है:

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

## सतहें और 3D सीरीज़

| विधि | क्या बनाती है |
| --- | --- |
| `ax.frame()` | `Scene3D` के भीतर माउंट करने के लिए 3D अक्ष रूलर और टिक चिह्न। |
| `ax.plot_surface(f)`, `ax.plot_parametric_surface(f)` | ऊँचाई क्षेत्र `z = f(x, y)` या पैरामीट्रिक `[x, y, z] = f(u, v)` (लाइव सिग्नल के लिए `parameter=` पास करें, और लाइव 3D सीरीज़ को `Scene3D` या `sig` बाइंडिंग के भीतर रखें)। |
| `ax.plot_parametric_curve(f)`, `ax.plot_line_graph(points)`, `ax.scatter(points)` | डेटा निर्देशांकों में 3D कर्व, पॉलीलाइन और बिंदु समूह। |
| `ax.c2p([x, y, z])`, `ax.p2c(point)` | 3D डेटा निर्देशांकों और वर्ल्ड-स्पेस लंबाई के बीच रूपांतरण ([3D ठोस, तीर या `project3d` लेबल](../elements/scenes.md#3d-scenes-and-geometry) रखने के लिए)। |

## फ़्लो फ़ील्ड और स्ट्रीमलाइंस

`ax.streamline(f, seed=..., dt=..., steps=..., stride=...)` एक सीड बिंदु से 3D
वेग कॉलबैक `[vx, vy, vz] = f(x, y, z)` का समाकलन करता है, जबकि
`ax.streamlines(f, seeds=...)` साझा स्टाइलिंग के साथ एक बैच ट्रेस करता है।
`point_on_path3d(curve, progress)` पथ के साथ एक वर्ल्ड बिंदु सैंपल करता है, और
`StreamlineFlash` उस पर चलती हुई पल्स को एनिमेट करता है:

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

## वेक्टर फ़ील्ड

`ax.vector_field(f, samples=..., vector_scale=..., max_length=...)` उसी 3D
कॉलबैक को एक नियमित जालक पर सैंपल करता है और स्केल किए गए दिशा तीर बनाता है जो
ग्रिड अंतराल के पास सहजता से छोटे हो जाते हैं:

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
