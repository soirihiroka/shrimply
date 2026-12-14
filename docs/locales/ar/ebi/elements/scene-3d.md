# Scene3D

ضع الكائنات ثلاثية الأبعاد داخل `Scene3D` لمنحها كاميرا مشتركة ومخزن عمق مشتركًا. حدّد موضع الطبقة الناتجة في لوحة الرسم باستخدام عناصر التحكم في التخطيط والتحريك نفسها المتاحة لعنصر Box.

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

يطبق `Transform3D` قياسًا متجانسًا، ثم دورانًا حول محاور x/y/z، ثم إزاحة. استخدم إشارة لأي مُدخل تحويل. تقبل الكاميرا `azimuth` و`elevation` و`roll` و`target` و`zoom` و`focal_distance`. فعّل `perspective` للحصول على إسقاط منظوري.

## الهندسة ثلاثية الأبعاد

| استخدم | لبناء |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | مجسمات صندوقية الشكل. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | مجسمات مستديرة بنصف قطر ودقة أخذ عينات قابلين للضبط. |
| `Line3D(start, end)`, `Dot3D(point)` | قطعة أسطوانية أو علامة كروية عند نقطة في الفضاء العالمي. |
| `Arrow3D(start, end)` | سهم مُختبَر العمق برأس مواجه للشاشة. |
| `Mesh3D(points, triangles)` | شبكة مثلثية بفهارس مثلثات تبدأ من الصفر. كل نقطة هي `[x, y, z]` بوحدات الطول. |
| `SurfaceGrid(points, columns)` | سطح مكوّن من صفوف من النقاط، بعدد ثابت من الأعمدة. |
| `Path3D`, `Scatter3D`, `Wireframe` | مسارات بعرض الشاشة، وعلامات نقطية، وحواف شبكات. |

تُظلّل المجسمات والشبكات المفهرسة افتراضيًا. استخدم `smooth=true` على `Sphere` أو `Torus` أو `Dot3D` لاستيفاء الإضاءة عبر السطح. ويمكن لـ `Mesh3D` توفير اتجاه واحد في `normals` لكل رأس. يوسّط العرض التوضيحي كرةً ذات تظليل ناعم داخل فتحة حلقة ذات تظليل مسطح، كما أن المكعب ذو تظليل مسطح أيضًا. مرّر `lit=false` للاحتفاظ بلون التعبئة المحدد. استخدم لونًا مع قناة ألفا لتحقيق الشفافية الجزئية. يحلّ WebGPU الرؤية المعتمة لكل عينة ويركّب الهندسة شبه الشفافة باستخدام المزج الموزون.

## وضع المخططات والتعليقات التوضيحية في المشهد

تُنتج `ThreeDAxes.frame()` و`ax.plot_surface(f)` و`ax.plot_parametric_curve(f)` كائنات لعنصر `Scene3D` نفسه. استخدم `ax.c2p([x, y, z])` لوضع المجسمات عند إحداثيات البيانات. راجع [المخططات ثلاثية الأبعاد](charts/3d-plots.md) للاطلاع على انتقالات الكاميرا، والأسطح، وخطوط الانسياب، والحقول المتجهية.

لجعل تسمية قائمة تتبع نقطة في المشهد، استخدم `project3d(point, camera, depth=depth)` لتحديد موضعها ثنائي الأبعاد. وضع التسمية مباشرة في لوحة الرسم لإبقاء موضعها مستقلًا عن الكاميرا.

## مظلّلات الشبكات (Mesh shaders)

عيّن `opaque = true` على كائن `Mesh3D` الذي يُخرج مظلّل الأجزاء أو لون التعبئة الخاص به لونًا معتمًا بالكامل دائمًا، حتى يتمكن WebGPU من تخطي مرحلة الشفافية الخاصة به.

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

### محيط متحرك

تولّد وحدة معالجة الرسوميات ثلاثة مستويات شبكية بعرض 289 و145 و73 رأسًا. وتربط المثلثات المستويات المتجاورة على طول حوافها المشتركة. وتتلاشى نطاقات الأمواج كلما اقتربت أطوالها الموجية من تباعد الشبكة المحلي أو تباعد البكسل. وتكمن موجة طويلة هادئة تحت نطاقين متوسطَي المقياس وأكثر قوة وطبقة أدق من التموّج الهندسي المتقطع. تستخدم الموجة الطويلة والأمواج الرئيسية ضوضاء Perlin المحسّنة، تليها ضوضاء simplex للأمواج الثانوية والتموّجات المتقطعة. ويغيّر تشويه simplex التباعد بين القمم واتجاهها. يزيح مظلّل الرؤوس الشبكة ويحسب التشتت تحت السطحي للقمم المضاءة من الخلف. ويستخدم مظلّل الأجزاء حقل الأمواج نفسه لحساب ناظم السطح، ويضيف زبدًا أبيض متقطعًا على القمم العالية، ويستخدم `FragmentContext.pixel_size` لترشيح ثمانية أوكتافات من تموّجات simplex. كما تأخذ السماء وانعكاسات Fresnel عيناتها من البانوراما ذات النطاق الديناميكي العالي (HDR) المحمّلة عن بُعد نفسها.

```ebi-scene
../scenes/mesh_shaders.ebi
```

[مصدر المشهد](../scenes/mesh_shaders.ebi) ·
[صورة Kloppenheim 06 (Pure Sky) HDRI، رخصة CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[أوكتافات ضوضاء Blender](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
