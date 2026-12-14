# 3D प्लॉट्स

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

## सतहें और सीरीज़

| उपयोग करें | क्या बनाने के लिए |
| --- | --- |
| `ax.plot_surface(f)`, `ax.plot_parametric_surface(f)` | ऊँचाई `z = f(x, y)` या `f(u, v)` द्वारा लौटाए गए बिंदु `[x, y, z]`। |
| `ax.plot_parametric_curve(f)`, `ax.plot_line_graph(points)`, `ax.scatter(points)` | 3D डेटा निर्देशांकों में कोई कर्व या बिंदु। |
| `SurfaceGrid`, `Wireframe`, `Path3D`, `Scatter3D`, `Arrow3D` | वर्ल्ड निर्देशांकों में ज्योमेट्री, जैसे `[20pt, 30pt, 0pt]`। |

एक ही `Scene3D` के भीतर मौजूद सीरीज़ उसका कैमरा साझा करती हैं। सिग्नल्स की मदद से कैमरे,
`depth`, या सीरीज़ की सूची को एनिमेट करें। लाइव वर्टेक्स वाली सतह के लिए `SurfaceGrid` का
उपयोग करें, पर्सपेक्टिव प्रोजेक्शन के लिए `perspective=true` सेट करें, और किसी सीधे 2D लेबल
को 3D बिंदु से जोड़े रखने के लिए `project3d(point, camera, depth=depth)` का उपयोग करें।
मेश और सॉलिड्स के लिए [Scene3D](../scene-3d.md) देखें।

`ax.c2p([x, y, z])` डेटा निर्देशांकों को वर्ल्ड लंबाइयों में बदलता है और `ax.p2c(point)`
उन्हें वापस बदलता है।

## फ़्लो फ़ील्ड और स्ट्रीमलाइंस

`ax.streamline` किसी सीड बिंदु से एक 3D वेक्टर फ़ील्ड कॉलबैक को इंटीग्रेट करता है, और
`ax.streamlines(f, seeds=...)` साझा स्टाइलिंग के साथ कई पाथ ट्रेस करता है। `dt`
इंटीग्रेशन स्टेप तय करता है, `steps` स्टेप की संख्या तय करता है, और `stride` नियंत्रित
करता है कि कौन से सैंपल कर्व एंकर बनें। `StreamlineFlash` किसी पाथ के साथ `0` से `1`
प्रगति तक ट्रेस को एनिमेट करता है (`span=1` मिटाने से पहले पूरा ट्रेस खींचता है), और
`point_on_path3d` कर्व के साथ एक वर्ल्ड स्थिति का सैंपल लेता है।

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

`ax.vector_field` उसी कॉलबैक सिग्नेचर का उपयोग करके एक ग्रिड का सैंपल लेता है और प्रवाह की
दिशा दिखाने वाले तीर खींचता है। ग्रिड अंतराल के करीब तीर सहज रूप से छोटे हो जाते हैं; तीरों
की लंबाई नियंत्रित करने के लिए `max_length` या `vector_scale` का उपयोग करें। वर्ल्ड
निर्देशांकों में किसी अकेले तीर के लिए `Arrow3D(start, end)` का उपयोग करें।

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
