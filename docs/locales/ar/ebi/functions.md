# الدوال

امنح الدالة معاملات مُنمَّطة ونوع إرجاع، ثم استدعها بالاسم أو باستخدام [صيغة وسوم XML](syntax.md#xml-tag-syntax).

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

تدعم الدوال المعمّمة (Generic) القيم الافتراضية لمعاملات النوع (`<T = Data>`) والقيود (`<T: Numeric>`). مرّر وسائط النوع بترتيب التصريح أو سمّها، كما في `choose<Right = String>(...)`. تسبق الوسائط الموضعية الوسائط المُسمّاة. ويمكن لوسيط النوع الذي تحذفه أن يُستنتج تلقائيًا أو يستخدم قيمته الافتراضية المُصرّح بها. كما تقبل أسماء الأنواع المعمّمة المستعارة الوسائط المُسمّاة أيضًا.

## الدوال النقية والإمكانات

تكون الدوال نقية (Pure) افتراضيًا: يمكنها قراءة وسائطها، وقيم `let` الخارجية غير القابلة للتعديل، والدوال المساعدة النقية، كما يمكنها تعديل المتغيرات المؤقتة المحلية. أما قراءة الحالة الخارجية أو كتابتها، أو استقبال إشارات حية، أو تنفيذ عمليات قراءة خارجية فيتطلب التصريح بإمكانات صريحة في تعريف الدالة:

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- تتيح `mut` المعاملات القابلة للتعديل وعمليات الكتابة الملحوظة.
- تتيح `sig` معاملات الإشارات الحية وإرجاع الإشارات.
- تتيح `ref` قراءة الحالة الخارجية القابلة للتعديل أو حالة الإشارات أو الموارد الخارجية.

تُعد الإمكانات جزءًا من نوع الدالة (مثل `fn (value: Number): Number` أو `fn<ref> (): Number`)، ويجب أن يسمح المُستدعي بكل إمكانية تتطلبها الدوال التي يستدعيها. تُعدّ `assert(condition, message=...)` المنطقية واستعلامات البيانات للقراءة فقط نقية.

## معاملات الإشارات والقيم المُرجعة

يأخذ المعامل العادي عيّنة من القيمة الحالية وقت الاستدعاء. ميّز المعامل ونوع الإرجاع بالكلمة `sig` (وامنح الدالة الإمكانية `<sig>`) لإبقاء القيم حية:

```ebi
fn<sig> twice(sig value: Number): sig Number {
    return value * 2
}

mut count = 1
sig doubled = twice(count)
let saved = doubled
count = 2
assert(doubled == 4)
assert(saved == 2)
```

يقبل معامل `sig` الثوابت أيضًا. اكتب `: sig List<Number>` لإرجاع قائمة حية.

## الدوال المجهولة

تستخدم الدوال المجهولة الصيغة نفسها للمعاملات المُنمَّطة ونوع الإرجاع، وتلتقط الارتباطات المعجمية (Lexical bindings):

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## التطبيق الجزئي

قدّم وسيطًا مُسمّى واحدًا أو أكثر لدالة ذات بند واحد مع ترك وسيط مطلوب واحد على الأقل مفتوحًا لإنشاء دالة جديدة للمعاملات المتبقية. يتحقق Ebi من أنواع الوسائط المربوطة فورًا. وبمجرد تقديم جميع الوسائط المطلوبة، يستدعي Ebi الدالة ويملأ أي معاملات اختيارية محذوفة بقيمها الافتراضية.

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

تُؤخذ عيّنة من الوسائط العادية المربوطة عند إنشاء الدالة الجزئية، بينما تبقى معاملات `sig` المربوطة حية. يمكن تمرير الدوال الجزئية كوسائط، أو إرجاعها، أو تخزينها في السجلات أو القوائم، أو تمريرها إلى [دوال GPU](#gpu-functions).

## بنود الدوال المحروسة

يمكن للدالة التصريح بعدة بنود منفصلة تُختار عبر قيم نصية حرفية أو تقييدات عددية:

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

يمثل `Int` تقييدًا صحيحًا للنوع `Number`. تتطلب المقارنات وحدات متطابقة (مثل `Duration <= 1s`). يجب أن تكون نطاقات البنود منفصلة بما يمكن إثباته؛ فالبنود المتداخلة تُعد خطأً في التصريف بدلًا من حلّها وفق ترتيبها في المصدر.

## توثيق الدوال

ضع أسطر تعليقات متتالية تبدأ بـ `#` أو `##` مباشرة فوق التصريح بالدالة لتوثيقها. يعرض خادم اللغة ملخص Markdown عند التمرير، والإكمال التلقائي، ومساعدة التوقيع. استخدم `@param` للمعاملات، و`@returns` للنتيجة، و`@example` للأمثلة:

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

اكتب تعليقات توثيقية منفصلة فوق بنود التحميل الزائد لوصف كل بند.

## دوال GPU

يمكن لأي دالة Ebi تأخذ `ctx: ShaderContext` وتُرجع `Color` أن تعمل على GPU لكل وحدة نسيج (Texel) عبر `ShaderTexture` أو `Material.shader`. استخدم [التطبيق الجزئي](#partial-application) لربط المتغيرات الموحّدة (Uniforms) ومعاملات `sig` الحية بالاسم:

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
let ripple_shader = rings(phase = phase, shadow = Color("dark4"), tint = Color("blue1"))
let plasma_shader = plasma(phase = phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = plasma_shader)}/>
    </Box>
</Box>
animate(progress, to = 1, duration = 6s, ease = "linear")
```

### `ShaderContext` والمجموعة الفرعية المدعومة

- توفّر `ctx.u` و`ctx.v` و`ctx.uv` إحداثيات مُطبَّعة تبدأ من الزاوية العلوية اليسرى.
- توفّر `ctx.resolution` حجم الخامة بالبكسل، وتمثّل `ctx.aspect` نسبة العرض إلى الارتفاع، وتوفّر `ctx.dpi` قيمة DPI لمنفذ العرض.
- تبقى الوسائط المربوطة خاضعة للتحقق من الأنواع؛ وتُؤخذ عيّنة من معاملات `sig` المربوطة في كل إطار لتحديث خامة GPU تلقائيًا.
- احذف `size` في `ShaderTexture` لمطابقة أبعاد البكسل لإطار `Image`، أو مرّر `size` لإنشاء [خامة (Texture)](types/textures.md) بدقة ثابتة.
- أنواع المدخلات المربوطة المدعومة: `Number` بدون وحدة، و`Bool`، و`Color`، والقوائم العددية ذات الحجم الثابت.
- تراكيب الجسم المدعومة: العمليات الحسابية، والمقارنات، و`let`، و`if`، و`return`، وفهرسة القوائم الثابتة، و`Rgb`، وقيم `Color` الحرفية، وقراءة قنوات RGB، والدوال الرياضية المدعومة، والاستدعاءات المباشرة للدوال المساعدة النقية. يستخدم التقييم على GPU أعدادًا عشرية بدقة 32 بت؛ أرجِع قنوات لون مُطبَّعة ومحدودة.

### العمليات الحسابية على CPU وGPU

تتشارك شيفرات Ebi العادية ومظلّلات الخامات والمواد والرؤوس والأجزاء (Fragment) العمليات القياسية والمتجهة. تشمل العمليات القياسية `fract` و`lerp` و`smoothstep` و`clamp` والدوال المثلثية. وتشمل العمليات المتجهة `dot` و`norm` و`normalize` و`cross`. استخدم قوائم ثابتة الطول من رقمين إلى أربعة أرقام لمتجهات المظلّل، وثلاثة أرقام للدالة `cross`. يؤدي تطبيع متجه صفري إلى إرجاع الصفر.

تأخذ كلتا دالتي ضجيج التدرج قائمة ثنائية العناصر `List<Number, 2>` وتُرجعان `[value, dx, dy]`، حيث `dx` و`dy` هما المشتقتان الجزئيتان التحليليتان بالنسبة إلى إحداثيات الإدخال. استخدمهما في شيفرة Ebi العادية وفي مظلّلات الرؤوس والأجزاء للشبكات.

| الدالة | الشبكة والاستيفاء |
| --- | --- |
| `perlin_noise([x, y])` | ضجيج Perlin المحسّن مع استيفاء خماسي على شبكة مربعة. |
| `simplex_noise([x, y])` | ضجيج التدرج Simplex مع تضاؤل شعاعي على شبكة مثلثية. |

### تصدير WGSL

تُرجع الدالة `shader_wgsl(shader = ripple_shader)` شيفرة الحوسبة WGSL المولّدة دون تشغيل تمريرة GPU. يربط مضيف WebGPU خامة تخزين RGBA8 عند المجموعة 0 والارتباط 0 ويرسلها في مجموعات عمل 8×8. أما الارتباط 1 فهو مخزن مؤقت للقراءة فقط من أعداد عشرية 32 بت مكدّسة يبدأ بقيمة DPI متبوعة بالوسائط المربوطة عند الإزاحات المسماة في الشيفرة المولّدة (يستخدم `Bool` القيمتين 0/1؛ ويستخدم `Color` قنوات sRGBA مستقيمة).
