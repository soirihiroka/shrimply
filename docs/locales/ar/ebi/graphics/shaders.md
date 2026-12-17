# المظلّلات (Shaders)

اكتب دوال Ebi مُنمّطة تُترجم إلى مظلّلات WebGPU لخامات ثنائية الأبعاد ومواد الصناديق
والشبكات ثلاثية الأبعاد القابلة للبرمجة، باستخدام [التطبيق الجزئي](../functions.md#partial-application)
لربط الثوابت ومتغيرات `sig` الموحّدة الحية بالاسم.

## مظلّلات البكسل ثنائية الأبعاد

يمكن لأي دالة Ebi نقية أو من نوع `<sig>` تأخذ `ctx: ShaderContext` وتعيد
`Color` تشغيل `ShaderTexture(shader=...)` أو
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

### `ShaderContext` والمجموعة الفرعية للمظلّل

- `ctx.u` و`ctx.v` و`ctx.uv` هي إحداثيات معيارية ضمن `0..1`
  بدءاً من الزاوية العلوية اليسرى؛ و`ctx.resolution` هي `[width, height]`
  بالبكسل؛ و`ctx.aspect` هي `width / height`؛ و`ctx.dpi` هي كثافة النقاط (DPI) لمنفذ العرض.
- احذف `size` في `ShaderTexture(shader=...)` لمطابقة حجم البكسل
  لعنصر [`Image`](../elements/media.md) العارض تلقائياً، أو مرّر
  `size=[w, h]` لخبز [`Texture`](textures.md) بحجم ثابت.
- `Number` بدون وحدة، و`Bool`، و`Color`، وقوائم `List`
  رقمية ذات حجم ثابت. تُعاد معاينة معاملات `sig` المرتبطة في كل إطار.
- العمليات الحسابية، والمقارنات، و`let`، و`if`، و`return`، وفهرسة
  القوائم الثابتة، و`Rgb`، وقيم `Color` الحرفية، وقراءة قنوات `.to_rgb()`، ودوال
  الرياضيات المشتركة، واستدعاء الدوال المساعدة النقية (تُقيَّم بدقة فاصلة عائمة 32 بت على GPU).
- تُعيد `shader_wgsl(shader=ripple_shader)` نص شيفرة
  مظلّل الحوسبة WGSL المُترجم دون إرسال تمريرة إلى GPU.

## الرياضيات والضوضاء المشتركة بين CPU وGPU

تشترك تعبيرات Ebi العادية ومظلّلات GPU في العمليات القياسية (`fract`،
`lerp`، `smoothstep`، `clamp`، والدوال المثلثية)، وعمليات المتجهات على القوائم
الرقمية المكونة من 2 إلى 4 عناصر (`dot`، `norm`، `normalize`، و`cross` ذات 3 عناصر،
حيث يُعيد تطبيع المتجه الصفري صفراً)، وضوضاء التدرّج ثنائية الأبعاد مع مشتقات
تحليلية:

| الدالة | القيمة المُعادة | الشبكة والاستيفاء |
| --- | --- | --- |
| `perlin_noise([x, y])` | `[value, dx, dy]` | ضوضاء بيرلين المحسّنة باستيفاء من الدرجة الخامسة على شبكة مربعة. |
| `simplex_noise([x, y])` | `[value, dx, dy]` | ضوضاء تدرّج سيمبلكس بتضاؤل شعاعي على شبكة مثلثية. |

## مظلّلات الشبكات ثلاثية الأبعاد

يدعم [`Mesh3D`](../elements/scenes.md#3d-scenes-and-geometry) أربع مراحل GPU
اختيارية، إما لإزاحة وتظليل شبكة موجودة أو لتوليد الرؤوس والمثلثات
إجرائياً على GPU. اضبط `opaque=true` عندما يكون إخراج المقطع
معتمًا تماماً دائماً لتخطي تمريرة الشفافية.

| معامل `Mesh3D` | معامل السياق | نوع الإرجاع | الغرض |
| --- | --- | --- | --- |
| `vertex` | `ctx: VertexContext` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | `List<Length, 3>` أو `{position: List<Length, 3>, varying: V}` | إزاحة رؤوس فضاء الكائن وإخراج ما يصل إلى 8 مكونات متغيرة (varying) مستوفاة اختيارياً. |
| `fragment` | `ctx: FragmentContext` (`{position, normal, front_facing: Bool, pixel_size: Length}`)، بالإضافة إلى `varying: V` اختياري | `Color` | تظليل كل مقطع؛ يمكنه ربط ما يصل إلى 4 معاملات [`Texture`](textures.md) واستدعاء `tex.sample(uv, repeat_x=...)`. |
| `generate_vertex` (مع `vertex_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `MeshVertex` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | بناء رؤوس الشبكة إجرائياً على GPU دون رفع قوائم رؤوس من CPU. |
| `generate_triangle` (مع `triangle_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `List<Number, 3>` | إخراج ثلاثيات فهارس الرؤوس الصفرية `[i0, i1, i2]` على GPU. |

### تشويه الرؤوس والمقاطع

```ebi-scene
../scenes/mesh_ball.ebi
```

### توليد شبكة إجرائية على GPU (محيط)

شبكة محيط إجرائية مولَّدة على GPU باستخدام `generate_vertex` و`generate_triangle`:

```ebi-scene
../scenes/mesh_shaders.ebi
```

[مصدر المشهد](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[أوكتافات ضوضاء Blender](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
