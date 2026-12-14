# Scene3D

מקמו אובייקטים תלת-ממדיים בתוך `Scene3D` כדי להעניק להם מצלמה וחוצץ עומק (depth buffer) משותפים. מקמו את השכבה המתקבלת בקנבס באמצעות אותם פקדי פריסה ואנימציה של Box.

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

`Transform3D` מחיל קנה מידה אחיד, סיבוב בצירי x/y/z ואז הזזה. ניתן להשתמש באות עבור כל קלט טרנספורמציה. המצלמה מקבלת `azimuth`, `elevation`, `roll`, `target`, `zoom` ו-`focal_distance`. הפעילו `perspective` להיטל פרספקטיבי.

## גאומטריה

| שימוש | ליצירת |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | גופים דמויי תיבה. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | גופים עגולים עם רדיוס ורזולוציית דגימה הניתנים להגדרה. |
| `Line3D(start, end)`, `Dot3D(point)` | מקטע גלילי או סמן כדורי בנקודה במרחב העולם. |
| `Arrow3D(start, end)` | חץ עם בדיקת עומק וראש הפונה אל המסך. |
| `Mesh3D(points, triangles)` | רשת תלת-ממדית עם אינדקסי משולשים מבוססי-אפס. כל נקודה היא `[x, y, z]` ביחידות אורך. |
| `SurfaceGrid(points, columns)` | משטח משורות של נקודות, עם מספר קבוע של עמודות. |
| `Path3D`, `Scatter3D`, `Wireframe` | נתיבים, סמנים וקצוות רשת ברוחב קבוע במסך. |

גופים ורשתות מאונדקסות מוצללים כברירת מחדל. השתמשו ב-`smooth=true` על `Sphere`, `Torus` או `Dot3D` כדי לבצע אינטרפולציה של התאורה לאורך המשטח. `Mesh3D` יכולה לספק כיוון אחד ב-`normals` עבור כל קודקוד. ההדגמה ממרכזת כדור בהצללה חלקה בתוך פתח של טורוס בהצללה שטוחה. גם הקובייה היא בהצללה שטוחה. העבירו `lit=false` כדי לשמור על צבע המילוי שצוין. השתמשו בצבע עם alpha לשקיפות חלקית. WebGPU פותר נראות אטומה לכל דגימה וממזג גאומטריה שקופה למחצה באמצעות מיזוג משוקלל (weighted blending).

## שילוב גרפים והערות בסצנה

`ThreeDAxes.frame()`, `ax.plot_surface(f)` ו-`ax.plot_parametric_curve(f)` מפיקים אובייקטים עבור אותה `Scene3D`. השתמשו ב-`ax.c2p([x, y, z])` כדי למקם גופים בקואורדינטות נתונים. ראו [תרשימים תלת-ממדיים](charts/3d-plots.md) עבור מעברי מצלמה, משטחים, קווי זרימה ושדות וקטוריים.

כדי שתווית זקופה תעקוב אחר נקודה בסצנה, השתמשו ב-`project3d(point, camera, depth=depth)` עבור המיקום הדו-ממדי שלה. מקמו תווית ישירות בקנבס כדי שמיקומה לא יהיה תלוי במצלמה.

## שיידרים לרשתות

הגדירו `opaque = true` על `Mesh3D` ששיידר הפרגמנטים או המילוי שלה תמיד מפיקים
צבע אטום לחלוטין, כך ש-WebGPU יוכל לדלג על מעבר השקיפות.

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

### אוקיינוס מונפש

ה-GPU יוצר שלוש רמות רשת עם 289, 145 ו-73 קודקודים לרוחב.
משולשים מחברים רמות שכנות לאורך הקצוות המשותפים שלהן. רצועות גלים דועכות
כאשר אורכי הגל שלהן מתקרבים למרווח הרשת או הפיקסלים המקומי.
גל ארוך ועדין מונח מתחת לשתי רצועות ביניים חזקות יותר ולשכבה עדינה יותר של
גלי משנה גאומטריים. הגל הארוך והגלים הראשיים משתמשים ברעש Perlin משופר,
ולאחריהם רעש simplex עבור הגלים המשניים והאדוות. עיוות simplex מגוון את
המרווח והכיוון של פסגות הגלים. שיידר הקודקודים מסיט את הרשת ומחשב פיזור
תת-משטחי (subsurface scattering) עבור פסגות מוארות מאחור. שיידר הפרגמנטים
משתמש באותו שדה גלים עבור נורמל המשטח, מוסיף קצף שבור על פסגות גבוהות,
ומשתמש ב-`FragmentContext.pixel_size` כדי לסנן שמונה אוקטבות של אדוות simplex.
השמיים והשתקפויות Fresnel דוגמים את אותה פנורמת HDR שנטענה מרחוק.

```ebi-scene
../scenes/mesh_shaders.ebi
```

[קוד המקור של הסצנה](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[אוקטבות רעש ב-Blender](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
