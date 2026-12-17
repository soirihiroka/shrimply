# المشاهد ثنائية وثلاثية الأبعاد

يؤطّر `Scene2D` و`Scene3D` العناصر أو الكائنات ثلاثية الأبعاد عبر كاميرا قابلة للتحريك، ويوفّران دوال إسقاط مطابقة لكي تتبع التسميات ثنائية الأبعاد المستقيمة نقاط فضاء العالم.

| البُعد | الحاوية | الكاميرا | الإسقاط بين فضاء العالم والشاشة |
| --- | --- | --- | --- |
| **2D** | `Scene2D(camera=...)` | `Camera2D(target=[0pt, 0pt], zoom=1, rotation=0deg)` | `project2d(point, camera)` و`unproject2d(pos, camera)` |
| **3D** | `Scene3D(camera=..., depth=1)` (الاسم البديل `Plot3D`) | `Camera3D(azimuth, elevation, roll, target, zoom, perspective, focal_distance)` | `project3d(point, camera, depth=depth)` |

كلتا الحاويتين عبارة عن عناصر `Element` عادية يمكنك تحديد حجمها وقصّها (`overflow="hidden"`) ووضعها داخل [`Box`](../layout.md). أبقِ طبقات HUD الثابتة والتسميات المستقيمة خارج حاوية المشهد حتى لا يشوّه دوران الكاميرا أو تقريبها مظهر الخطوط.

## المشاهد والكاميرات ثنائية الأبعاد

```ebi-scene
../scenes/camera.ebi
```

- يقوم `Camera2D(target=[x, y], zoom=1, rotation=0deg)` بتوسيط `target` داخل منفذ عرض `Scene2D`. يجب أن تبقى قيمة `zoom` موجبة؛ وتُدير قيمة `rotation` الموجبة الكاميرا في اتجاه عقارب الساعة (مما يُدير المحتوى المرئي عكس اتجاه عقارب الساعة).
- يحوّل `project2d(point, camera)` نقطة عالمية ثنائية الأبعاد إلى إحداثيات شاشة نسبية إلى مركز العرض (للتسميات المستقيمة مثل *Finish* أعلاه)، ويقوم `unproject2d(position, camera)` بالتحويل العكسي. يقبل كلاهما قيم `sig` تفاعلية.
- داخل `Scene2D` أو خارجه، استخدم [`Attach(...)`](../layout.md#attachments-and-layout-queries) عندما ينبغي لعنصر ثنائي الأبعاد أن يتبع حدود تخطيط عنصر آخر مباشرة.

## المشاهد والهندسة ثلاثية الأبعاد

ضع المجسمات والشبكات ثلاثية الأبعاد و[المخططات ثلاثية الأبعاد](../charts/3d-plots.md) داخل `Scene3D` واحد حتى تتشارك كاميرا حية ومخزن عمق WebGPU:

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

يطبق `Transform3D(object, scale=..., rotation=[rx, ry, rz], translation=[x, y, z])` التحجيم المنتظم ثم دوران XYZ ثم الإزاحة بهذا الترتيب؛ ويقبل أي مُدخل إشارة (`sig`).

### المجسمات والعناصر الأولية والشبكات

| المُنشئ | الهندسة |
| --- | --- |
| `Cube(size)`، `Prism([width, length, height])` | مجسمات صندوقية الشكل. |
| `Sphere`، `Torus`، `Cylinder`، `Cone` | مجسمات منحنية مع `radius` و`samples` قابلين للضبط (يقوم `smooth=true` على `Sphere` أو `Torus` أو `Dot3D` باستيفاء النواظم السطحية). |
| `Line3D(start, end)`، `Dot3D(point)`، `Arrow3D(start, end)` | مقطع أسطواني، وعلامة نقطية كروية، وسهم خاضع لاختبار العمق برأس مواجه للشاشة. |
| `Mesh3D(points, triangles, normals=...)` | شبكة مثلثات مفهرسة (نقاط `[x, y, z]` بوحدات طول، وثلاثيات فهارس تبدأ من الصفر، وقيم `normals` اختيارية لكل رأس، و[مظلّلات شبكات GPU](../graphics/shaders.md#3d-mesh-shaders) اختيارية). |
| `SurfaceGrid(points, columns)` | سطح ذو رؤوس حية مبني من نقاط مرتبة صفًا تلو صف مع عدد أعمدة ثابت. |
| `Path3D`، `Scatter3D`، `Wireframe` | خطوط متعددة ثلاثية الأبعاد بعرض شاشة، وسحب نقطية، وحواف شبكات. |

تكون المجسمات والشبكات مضاءة افتراضيًا؛ مرّر `lit=false` للحصول على لون مسطّح غير مضاء، أو استخدم `Color` شبه شفاف للشفافية.

### الجمع بين المخططات ثلاثية الأبعاد والتسميات والمظلّلات

- تُدرج كائنات `ThreeDAxes` (`ax.frame()`، و`ax.plot_surface(f)`، و`ax.plot_parametric_curve(f)`) مباشرة داخل `Scene3D`، ويحوّل `ax.c2p([x, y, z])` إحداثيات البيانات إلى أطوال عالمية؛ راجع [المخططات والحقول ثلاثية الأبعاد](../charts/3d-plots.md).
- اربط `position` الخاص بالتسمية بـ `project3d(world_point, camera, depth=depth)` خارج `Scene3D` حتى تتبع النقطة ثلاثية الأبعاد مع بقائها مسطّحة على الشاشة.
- راجع [مظلّلات GPU](../graphics/shaders.md#3d-mesh-shaders).
