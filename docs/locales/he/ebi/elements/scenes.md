# סצנות דו-ממדיות ותלת-ממדיות

`Scene2D` ו-`Scene3D` ממסגרים אלמנטים או אובייקטים תלת-ממדיים דרך מצלמה הניתנת להנפשה, וחושפים פונקציות עזר מתאימות להטלה כדי שתוויות דו-ממדיות זקופות יוכלו לעקוב אחר נקודות במרחב העולם.

| ממד | מכולה | מצלמה | הטלה עולם ↔ מסך |
| --- | --- | --- | --- |
| **2D** | `Scene2D(camera=...)` | `Camera2D(target=[0pt, 0pt], zoom=1, rotation=0deg)` | `project2d(point, camera)` ו-`unproject2d(pos, camera)` |
| **3D** | `Scene3D(camera=..., depth=1)` (כינוי `Plot3D`) | `Camera3D(azimuth, elevation, roll, target, zoom, perspective, focal_distance)` | `project3d(point, camera, depth=depth)` |

שתי המכולות הן אלמנטים רגילים מסוג `Element` שניתן לקבוע את גודלם, לחתוך אותם (`overflow="hidden"`) ולמקם אותם בתוך [`Box`](../layout.md). השאירו שכבות HUD קבועות ותוויות זקופות מחוץ למכולת הסצנה כדי שסיבוב וזום המצלמה לא יעוותו את הטיפוגרפיה שלהן.

## סצנות ומצלמות דו-ממדיות

```ebi-scene
../scenes/camera.ebi
```

- `Camera2D(target=[x, y], zoom=1, rotation=0deg)` ממרכז את `target` בתוך חלון התצוגה של `Scene2D`. הערך של `zoom` חייב להישאר חיובי; `rotation` חיובי מסובב את המצלמה עם כיוון השעון (וכך מסובב את התוכן הגלוי נגד כיוון השעון).
- `project2d(point, camera)` ממפה נקודה דו-ממדית במרחב העולם לקואורדינטות מסך יחסית למרכז התצוגה (עבור תוויות זקופות כמו *Finish* למעלה), ו-`unproject2d(position, camera)` ממפה בחזרה. שניהם מקבלים ערכי `sig` תגובתיים.
- בתוך `Scene2D` או מחוצה לו, השתמשו ב-[`Attach(...)`](../layout.md#attachments-and-layout-queries) כאשר אלמנט דו-ממדי צריך לעקוב ישירות אחר גבולות הפריסה של אלמנט אחר.

## סצנות וגאומטריה תלת-ממדית

מקמו גופים תלת-ממדיים, רשתות ו[תרשימים תלת-ממדיים](../charts/3d-plots.md) בתוך `Scene3D` אחד כדי שיחלקו מצלמה חיה וחוצץ עומק של WebGPU:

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

`Transform3D(object, scale=..., rotation=[rx, ry, rz], translation=[x, y, z])` מפעיל קנה מידה אחיד, סיבוב XYZ והזזה בסדר זה; כל קלט מקבל אות (`sig`).

### גופים, פרימיטיבים ורשתות

| בנאי | גאומטריה |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | גופים בצורת תיבה. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | גופים מעוקלים עם `radius` ו-`samples` הניתנים להגדרה (`smooth=true` ב-`Sphere`, `Torus` או `Dot3D` מבצע אינטרפולציה של נורמלים על המשטח). |
| `Line3D(start, end)`, `Dot3D(point)`, `Arrow3D(start, end)` | מקטע גלילי, סמן נקודה כדורי וחץ עם בדיקת עומק וראש הפונה אל המסך. |
| `Mesh3D(points, triangles, normals=...)` | רשת משולשים ממוינת לפי אינדקסים (נקודות `[x, y, z]` ביחידות אורך, שלשות אינדקסים מבוססות-אפס, `normals` אופציונליים לכל קודקוד ו[שיידרים לרשתות ב-GPU](../graphics/shaders.md#3d-mesh-shaders) אופציונליים). |
| `SurfaceGrid(points, columns)` | משטח בעל קודקודים חיים הבנוי מנקודות בסדר שורות עם מספר עמודות קבוע. |
| `Path3D`, `Scatter3D`, `Wireframe` | קווים שבורים תלת-ממדיים בעובי מסך, ענני נקודות וצלעות רשת. |

גופים ורשתות מוארים כברירת מחדל; העבירו `lit=false` עבור צבע שטוח ללא תאורה, או השתמשו ב-`Color` שקוף למחצה לשקיפות.

### שילוב תרשימים תלת-ממדיים, תוויות ושיידרים

- אובייקטי `ThreeDAxes` (`ax.frame()`, `ax.plot_surface(f)`, `ax.plot_parametric_curve(f)`) מצטרפים ישירות לתוך `Scene3D`, ו-`ax.c2p([x, y, z])` ממיר קואורדינטות נתונים לאורכים במרחב העולם; ראו [תרשימים ושדות תלת-ממדיים](../charts/3d-plots.md).
- קשרו את `position` של תווית אל `project3d(world_point, camera, depth=depth)` מחוץ ל-`Scene3D` כדי שתעקוב אחר הנקודה התלת-ממדית ותישאר שטוחה על המסך.
- ראו [שיידרים ב-GPU](../graphics/shaders.md#3d-mesh-shaders).
