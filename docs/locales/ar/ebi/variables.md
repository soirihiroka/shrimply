# المتغيرات

```ebi-demo-open
mut level = 0.25
let track_width = 252pt
sig bar_width = track_width * level
sig diameter = 32pt + 88pt * level
sig angle = 180deg * level

<Box flex-col items-center gap-12 x_align={Align.Center} y_align={Align.Center}>
    <Box width={track_width} h-120>
        <Box absolute width={diameter} height={diameter} rounded-full bg-green3
            position={[-25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
        <Box absolute w-84 h-54 rounded-6 bg-orange2 rotation={angle}
            position={[25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
    </Box>
    <Text font_size={36pt} font_weight={650} fill="light1">{level:.0%}</Text>
    <Box width={track_width} h-8 rounded-full bg-dark3>
        <Box absolute width={bar_width} h-full rounded-full bg-blue3
            x_align={Align.Start} y_align={Align.Center} />
    </Box>
</Box>

animate(level, to=0.9, duration=1.4s, ease="smootherstep")
animate(level, to=0.25, duration=1.4s, ease="smootherstep")
```


## الروابط والتفاعلية

يمتلك Ebi ثلاث صيغ للربط:

- يلتقط `let` لقطة غير قابلة للتغيير من القيمة كما هي الآن.
- ينشئ `mut` مدخلًا قابلًا للتغيير يمكنك إعادة تعيينه أو تحريكه باستخدام `animate(...)`.
- يعرّف `sig` إشارة تفاعلية مشتقة من مدخلات أخرى تتحدّث تلقائيًا كلما تغيّرت تلك المدخلات.

الأسماء القياسية محمية، وتظليل رابط محيط يُعد خطأً.

تحتفظ سمات العناصر بالتعبيرات الحية. استخدم `let saved = level` عندما تحتاج إلى لقطة بدلًا من اعتماد حي. يجب أن تكون تعبيرات الإشارات نقية، ولا يمكن لتحريكين الكتابة في المدخل `mut` نفسه في الوقت ذاته.

لتمرير الإشارات الحية وإرجاعها في الدوال، راجع [معاملات الإشارات وقيمها المرجعة](functions.md#signal-parameters-and-returns). ولتحريك الإشارات بالإطارات المفتاحية، راجع [المنحنيات](types/curves.md).

## المدخلات المنعكسة

يكشف `reflect(default, key=..., label=...)` عن مدخل وقت تشغيل مكتوب الأنواع على نطاق الوحدة بحيث يمكن ضبط القيم في فاحص Shrimply، أو ساحة اللعب في المتصفح، أو [واجهة سطر الأوامر (CLI)](cli.md#reflected-input-overrides):

```ebi-demo
let title = reflect("Opening titles")
let accent = reflect(Color("blue3"), key="palette.accent", label="Accent Color")
let max_lines: Option<Number> = reflect(None)
let opacity: Percent<0%, 100%, 5%> = reflect(50%)
let style = { fill=reflect(Color("light1")), radius=reflect(12pt) }
{title=title, colors=[accent, style.fill], max_lines=max_lines, opacity=opacity, style=style}
```


### الأنواع الرقمية وأنواع الوحدات المحدودة

يُعلن `Percent<0%, 100%, 5%>` عن حد أدنى شامل، وحد أقصى شامل، وخطوة تحكم في الفاحص بهذا الترتيب. تستخدم الوسائط الثلاثة جميعها وحدة النوع الأساسي—على سبيل المثال، `Number<0.25, 3, 0.05>` لسرعة التشغيل أو `Duration<0s, 2s, 50ms>` للتأخير. تظل القيمة الصريحة مثل `53%` صالحة داخل الحدود، ويتحقق Ebi من الحدود لكل من القيم الافتراضية والتجاوزات.

سمِّ أيًّا من الوسائط لضبطها بشكل مستقل. على سبيل المثال، يُبقي `Length<step=1pt>` الطول غير محدود ويعطي عنصر التحكم الخاص به في الفاحص زيادة بمقدار 1 pt. يضبط `Length<12pt, step=1pt>` حدًا أدنى أيضًا. وتستخدم الحدود والزيادات المحذوفة إعدادات النوع الأساسي.

### قواعد الانعكاس

- المفاتيح الافتراضية هي `relative/file.ebi::variable_name` (بالإضافة إلى مسارات الحقول المتداخلة مثل `style.fill`). اضبط `key="..."` صريحًا للحفاظ على ثبات التجاوزات المحفوظة عبر عمليات إعادة تسمية المتغيرات؛ تفشل المفاتيح المكررة.
- يجب تنفيذ `reflect` مرة واحدة في نطاق الوحدة، خارج الدوال المساعدة والحلقات والتفرّعات. في تصريح `sig` يجب أن يكون هو المُهيّئ بالكامل؛ ضع الحسابات في إشارة منفصلة.

### مشاركة القيم بين المقاطع

في Shrimply، يمنح `let gain = reflect(100)` المقطعَ ثابتًا قابلًا للتعديل. استخدم `sig level = reflect(0.25)` عندما ينبغي للإدخال أن يقبل اتصالًا أيضًا. توفّر القيمة الافتراضية القيمة المحلية إلى أن تتجاوزها أو تصل مصدرًا.

اسبق `let` أو `sig` على المستوى الأعلى بالكلمة `export` لإتاحة قيمتها لمقاطع أخرى. على سبيل المثال، يصدّر هذا المشهد رقمًا متغيرًا ولونًا قابلًا للتعديل.

```ebi
export let accent = reflect(Color("red"))
mut progress = 0
export sig wave = progress * 0.5
<Box w-100 h-100 fill={accent} opacity={wave}/>
animate(progress, to=1, duration=2s)
```

في فاحص **Signals** الخاص بالمقطع المستقبِل، اختر تصديرًا متوافقًا من قائمة **source** الخاصة بالإدخال. تسرد القائمة المشاهد و[تعبيرات الخصائص](expressions.md) في التسلسل نفسه وتستبعد الاتصالات التي قد تنشئ حلقة دائرية. يأخذ Shrimply عيّنة من المصدر عند وقت التسلسل الحالي باستخدام ساعة المقطع المصدر نفسه. اختر **Local** لفصل الاتصال واستعادة قيمتك المحلية. يظهر التصدير المفقود باسم **Unavailable** حتى تفصل الاتصال أو تختار بديلًا.
