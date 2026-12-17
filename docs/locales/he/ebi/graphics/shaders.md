# שיידרים

כתבו פונקציות Ebi עם טיפוסים המתקמפלות לשיידרי WebGPU עבור טקסטורות דו־ממדיות,
חומרי תיבה ורשתות תלת־ממדיות ניתנות לתכנות, תוך שימוש ב־[החלה חלקית](../functions.md#partial-application)
כדי לקשור קבועים ו־uniforms חיים מסוג `sig` לפי שם.

## שיידרי פיקסלים דו־ממדיים

כל פונקציית Ebi טהורה או מסוג `<sig>` המקבלת `ctx: ShaderContext` ומחזירה
`Color` יכולה להניע את `ShaderTexture(shader=...)` או את
[`Material.shader(shader=...)`](materials-and-effects.md#surface-materials):

```ebi-demo-open
fn<sig> rings(ctx: ShaderContext, sig phase: Number, shadow: Color, tint: Color): Color {
    let x = ctx.aspect * (2 * ctx.u - 1) - 0.26 * cos(phase)
    let y = 2 * ctx.v - 1 - 0.26 * sin(phase)
    let distance = hypot(x, y)
    let wave = 0.5 + 0.5 * cos(20 * distance - 3 * phase)
    let glow = wave * wave / (1 + 1.15 * distance * distance)
    return Rgb(
        lerp(shadow.to_rgb().red, tint.to_rgb().red, glow),
        lerp(shadow.to_rgb().green, tint.to_rgb().green, glow),
        lerp(shadow.to_rgb().blue, tint.to_rgb().blue, glow),
    )
}

fn<sig> plasma(ctx: ShaderContext, sig phase: Number): Color {
    let x = ctx.aspect * (2 * ctx.u - 1)
    let y = 2 * ctx.v - 1
    let flow_x = x + 0.38 * sin(2 * y + 0.95 * cos(3 * x + phase))
    let flow_y = y + 0.33 * cos(2.4 * x - 0.95 * sin(3 * y - phase))
    let current = sin(3.8 * flow_x + 2.6 * flow_y + 1.4 * sin(2.7 * flow_y - phase))
    let shear = cos(1.7 * flow_x - 4.6 * flow_y + 1.2 * sin(2.1 * flow_x + phase))
    let seam = sin(4.5 * flow_y + 2.4 * flow_x + 1.6 * current)
    let glow = 0.5 + 0.24 * current + 0.18 * shear + 0.08 * seam
    let rim = 1 - abs(seam)
    let hue = TAU * (0.56 + 0.89 * glow - 0.21 * shear)
    let highlight = glow * glow * (0.6 * glow + 0.18 * rim * rim)
    let chroma = 0.5 * glow * (1 - highlight)
    return Rgb(
        highlight + chroma * (1 + cos(hue)),
        highlight + chroma * (1 + cos(hue - TAU / 3)),
        highlight + chroma * (1 + cos(hue + TAU / 3)),
    )
}

mut progress = 0
sig phase = TAU * progress
let ripple_shader = rings(phase=phase, shadow=Color("dark4"), tint=Color("blue1"))
let plasma_shader = plasma(phase=phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader=ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader=plasma_shader)}/>
    </Box>
</Box>
animate(progress, to=1, duration=6s, ease="linear")
```

### `ShaderContext` ותת־הקבוצה לשיידרים

- `ctx.u`, `ctx.v` ו־`ctx.uv` הם קואורדינטות מנורמלות בטווח `0..1`
  מהפינה השמאלית העליונה; `ctx.resolution` הוא `[width, height]`
  בפיקסלים; `ctx.aspect` הוא `width / height`; `ctx.dpi` הוא ה־DPI של חלון התצוגה.
- השמיטו את `size` ב־`ShaderTexture(shader=...)` כדי להתאים אוטומטית לגודל
  הפיקסלים של ה־[`Image`](../elements/media.md) המציג, או העבירו `size=[w, h]`
  כדי לאפות [`Texture`](textures.md) בגודל קבוע.
- `Number` חסר יחידות, `Bool`, `Color`, ורשימות `List` מספריות בגודל קבוע.
  ארגומנטי `sig` קשורים נדגמים מחדש בכל פריים.
- אריתמטיקה, השוואות, `let`, `if`, `return`, גישה לאינדקס קבוע ברשימה,
  `Rgb`, ערכי `Color` מילוליים, קריאת ערוצי `.to_rgb()`, פונקציות מתמטיות משותפות
  וקריאות לפונקציות עזר טהורות (מחושבות בנקודה צפה של 32 סיביות ב־GPU).
- `shader_wgsl(shader=ripple_shader)` מחזירה את מחרוזת קוד המקור של שיידר
  החישוב המקומפל ב־WGSL מבלי להריץ מעבר GPU.

## מתמטיקה ורעש משותפים ל־CPU ול־GPU

ביטויי Ebi רגילים ושיידרי GPU חולקים פעולות סקלריות (`fract`, `lerp`,
`smoothstep`, `clamp`, טריגונומטריה), פעולות וקטוריות על רשימות מספריות בנות
2–4 איברים (`dot`, `norm`, `normalize`, ו־`cross` תלת־איברי, כאשר נירמול וקטור
האפס מחזיר אפס), ורעש גרדיאנט דו־ממדי עם נגזרות אנליטיות:

| פונקציה | ערך מוחזר | סריג ואינטרפולציה |
| --- | --- | --- |
| `perlin_noise([x, y])` | `[value, dx, dy]` | רעש פרלין משופר עם אינטרפולציה ממעלה חמישית על סריג ריבועי. |
| `simplex_noise([x, y])` | `[value, dx, dy]` | רעש גרדיאנט סימפלקס עם דעיכה רדיאלית על סריג משולשי. |

## שיידרי רשתות תלת־ממדיות

[`Mesh3D`](../elements/scenes.md#3d-scenes-and-geometry) תומך בארבעה שלבי GPU
אופציונליים — להזזה והצללה של רשת קיימת או ליצירת קודקודים ומשולשים באופן
פרוצדורלי ב־GPU. הגדירו `opaque=true` כאשר פלט הפרגמנט אטום לחלוטין תמיד
כדי לדלג על מעבר השקיפות.

| פרמטר ב־`Mesh3D` | פרמטר הקשר | טיפוס החזרה | מטרה |
| --- | --- | --- | --- |
| `vertex` | `ctx: VertexContext` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | `List<Length, 3>` או `{position: List<Length, 3>, varying: V}` | הזזת קודקודים במרחב האובייקט ופליטה אופציונלית של עד 8 רכיבי `varying` מאונטרפלים. |
| `fragment` | `ctx: FragmentContext` (`{position, normal, front_facing: Bool, pixel_size: Length}`), וכן `varying: V` אופציונלי | `Color` | הצללת כל פרגמנט; יכול לקשור עד 4 ארגומנטים מסוג [`Texture`](textures.md) ולקרוא ל־`tex.sample(uv, repeat_x=...)`. |
| `generate_vertex` (עם `vertex_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `MeshVertex` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | בניית קודקודי הרשת באופן פרוצדורלי ב־GPU ללא העלאת רשימות קודקודים מה־CPU. |
| `generate_triangle` (עם `triangle_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `List<Number, 3>` | פליטת שלשות אינדקסי קודקודים מבוססי־אפס `[i0, i1, i2]` ב־GPU. |

### עיוות קודקודים ופרגמנטים

```ebi-scene
../scenes/mesh_ball.ebi
```

### יצירת רשת פרוצדורלית ב־GPU (אוקיינוס)

רשת אוקיינוס פרוצדורלית הנוצרת ב־GPU באמצעות `generate_vertex` ו־`generate_triangle`:

```ebi-scene
../scenes/mesh_shaders.ebi
```

[קוד המקור של הסצנה](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[אוקטבות רעש של Blender](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
