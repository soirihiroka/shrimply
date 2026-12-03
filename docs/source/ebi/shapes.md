# Shapes

```ebi-demo-open
bg(Color("#151922"))
let marker = <Box w-54 h-54 rounded-full fill="orange3" position={[-135pt, 0pt]} x_align={Align.Center} y_align={Align.Center}/>
let triangle = <Polygon points={[[0pt,-40pt], [43pt,32pt], [-43pt,32pt]]} fill="purple3"/>
let trail = <Polyline position={[130pt,0pt]} points={[[-34pt,22pt], [0pt,-26pt], [34pt,12pt]]} width={6pt} fill="blue2"/>
let guide = <Line position={[0pt, 65pt]} end={[344pt, 0pt]} width={1pt} fill="light5"/>
<Animation>{guide}{marker}{triangle}{trail}</Animation>
<Animation>
    {marker.shift([0pt, -38pt], duration=1s)}
    {triangle.rotate_to(180deg, duration=1s)}
    {trail.scale_to(1.2, duration=1s)}
</Animation>
<Animation>
    {marker.shift([0pt, 38pt], duration=1s)}
    {triangle.rotate_to(360deg, duration=1s)}
    {trail.scale_to(1, duration=1s)}
</Animation>
```

Change the polygon points or the path width. The dot is a square `Box` with `rounded-full`.

| Element | Give it |
| --- | --- |
| `Box` | Width, height, and a fill. Add `rounded-lg` or `radius={12pt}` to round the corners. |
| `Line` | An `end={[x, y]}` offset and a stroke `width`. |
| `Polyline` | At least two `points` and a stroke `width`. |
| `Polygon` | At least three `points`. Ebi closes the outline. |

Use [colors and gradients](colors.md) for fills and [animation methods](layout-and-animation.md#animation-methods) to move or reveal shapes.
