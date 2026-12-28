# الصورة والفيديو

استخدم `<Image>` لعرض الصور النقطية أو ملفات SVG أو [الكساءات الإجرائية](../graphics/textures.md) أو [مظلّلات البكسل ثنائية الأبعاد](../graphics/shaders.md#2d-pixel-shaders)، و`<Video>` لإضافة مقاطع الفيديو كطبقات داخل المشهد، و`<QrCode>` لتصيير رموز QR قابلة للمسح وفق معيار ISO/IEC 18004. تدعم العناصر الثلاثة القص بزوايا دائرية، وأنماط `fit`، و[تأثيرات `Effect` للبكسل عبر GPU](../graphics/materials-and-effects.md#gpu-pixel-effects) لكل طبقة.

```ebi-demo-open
let flowers = "https://cdn.jsdelivr.net/gh/mdn/shared-assets@bce59dcddb61940e27bb690b1298b1b311a4a7cf/videos/flower.mp4"
let insect = "https://upload.wikimedia.org/wikipedia/commons/0/04/Bumblebee_on_flowers.webm"
let speed: Number<0.25, 3, 0.05> = reflect(1, label="Playback speed")
mut intro = 0.0
mut split = 0.0
mut expand = 0.0
mut outro = 0.0

fn monochrome(amount: Number, red: Number, green: Number, blue: Number): List<Effect> {
    let luma = [0.2126, 0.7152, 0.0722] * amount
    let color = 1.0 - amount
    return amount == 0.0 ? [] : [Effect.channel_mixer(red=[color, 0, 0] + red * luma,
        green=[0, color, 0] + green * luma, blue=[0, 0, color] + blue * luma)]
}

let left = <Video src={flowers} width={100% - 52% * split} height={100% - 18% * split}
    position={[-25% * split, 0%]} radius={18pt * split} opacity={intro * (1.0 - expand)}
    effects={monochrome(split, 0.98, 0.67, 0.36)} fit="cover" offset={500ms} rate={speed} loop={true}/>
let right = <Video src={insect} width={48% + 52% * expand} height={82% + 18% * expand}
    position={[(76% - 51% * split) * (1.0 - expand), 0%]} radius={18pt * (1.0 - expand)} opacity={1.0 - outro}
    effects={monochrome(1.0 - expand, 0.35, 0.85, 0.98)} fit="cover" rate={speed} loop={true}/>

left
animate(intro, to=1.0, duration=650ms, ease="smootherstep")
wait(450ms)
right
animate(split, to=1.0, duration=1.2s, ease="spring")
wait(900ms)
animate(expand, to=1.0, duration=1.3s, ease="spring")
wait(700ms)
animate(outro, to=1.0, duration=650ms, ease="smootherstep")
wait(300ms)
```

[مقطع الزهرة من MDN](https://github.com/mdn/shared-assets/tree/main/videos) و[مقطع النحلة الطنانة بواسطة Роман Рябенко، رخصة CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## الصورة

مرّر كائن `Texture` أو `ShaderTexture(...)` أو مسارًا نسبيًا لملف `.ebi` أو عنوان HTTPS إلى `src`. يقبل `<Image>` جميع [تنسيقات الصور النقطية التي يفك ترميزها `Texture`](../graphics/textures.md#creating-and-loading-textures) بالإضافة إلى ملفات وعناوين SVG.

- حدّد `width` أو `height` للحفاظ على نسبة العرض إلى الارتفاع، أو حدّد البُعدين معًا مع `fit="cover"` للاقتصاص المتمركز.
- تقصّ استدارة الزوايا (`radius` و`rounded-lg` و`rounded-full`) الكساءات والصور النقطية وملفات SVG على حدٍّ سواء.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

### تحريك جزء من ملف SVG

استهدف معرّف `id` لعنصر أو مجموعة SVG قابلة للرسم (من دون `#`) باستخدام `part="needle"` لتصيير تلك الشجرة الفرعية وحدها، و`exclude="needle"` لتصيير كل ما عداها. تحافظ الطبقتان على `viewBox` الخاص بملف SVG وتحويلات العناصر السلف والأقنعة والقصّ، وتدوران حول مركز إطار الصورة (كما في [ملف SVG للقرص هذا](../../img/ebi-dial.svg)):

```ebi-demo-open
let dial = "https://raw.githubusercontent.com/soirihiroka/shrimply/main/docs/source/img/ebi-dial.svg"
let hand = <Image src={dial} part="needle" width={180pt} rotation={-125deg}
    x_align={Align.Center} y_align={Align.Center}/>
<Image src={dial} exclude="needle" width={180pt} x_align={Align.Center} y_align={Align.Center}/>
hand.rotate_to(95deg, duration=1.6s, ease="smootherstep")
hand.rotate_to(35deg, duration=900ms)
wait(400ms)
hand.rotate_to(-125deg, duration=900ms, ease="smootherstep")
```

يختار كل `<Image>` معرّف `id` فريدًا واحدًا على الأكثر ضمن شجرة الرسم الرئيسية (المعرّفات داخل `<defs>` أو المعرّفات المفقودة أو المكررة تفشل في وقت التحضير).

## الفيديو

تبدأ طبقة `<Video>` بالتشغيل عند إدراجها على الخط الزمني:

- يحدّد `offset` الطابع الزمني للبداية في الوسائط المصدرية.
- يضبط `rate` سرعة التشغيل (`1` للسرعة العادية، و`0.5` لنصف السرعة).
- يكرّر `loop=true` التشغيل باستمرار؛ وعندما تكون القيمة `false` يثبت الإطار الأخير.
- يصيّر `<Video>` الإطارات المرئية فقط؛ ضع الصوت المصاحب في مسار صوتي ضمن Shrimply.
- تتطلب المقاطع البعيدة في المتصفح عنوان HTTPS قابلًا للبحث مع تفعيل CORS وإتاحة ترويسة `Content-Range`.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

**Inochi2D**

ضع ملف `.inp` أو `.inx` محلياً بجانب ملف Ebi، واستخدم الأسماء الدقيقة للمعاملات وعقد الفيزياء من هيكلك. يوضح المثال التالي تدوير الرأس وتحرير جميع محركات الفيزياء ثم إعادة تشغيلها.

```ebi
let avatar = <Inochi2D src="Aka.inx" width={480pt} height={480pt}
    keys={[
        {at: 0s, name: "Head:: Yaw-Pitch", x: -0.7, y: 0},
        {at: 1s, name: "Head:: Yaw-Pitch", x: 0.7, y: 0}
    ]}
    switches={[
        {at: 800ms, node: "*", enabled: false},
        {at: 1500ms, node: "*", enabled: true}
    ]} />
Animation(children=[avatar])
wait(2s)
```

تتبع الأوقات ساعة تشغيل العنصر وتستخدم القيم نطاقات معاملات الهيكل؛ اضبط `y` على صفر للمعامل أحادي البعد. يستكمل كل مسار القيم خطياً من قيمته الافتراضية ويثبت على آخر مفتاح له. تبدأ الفيزياء مفعّلة ما لم تضبط `physics={false}`، واستبدل `*` باسم محرك للتحكم في ذلك المحرك وحده. يسود آخر مفتاح قابل للتطبيق، وعند التعطيل يترك المحرك معامله المستهدف متاحاً للتحريك المباشر.

يدعم المصيّر إكساءات PNG وTGA والأجزاء والمركبات ومجموعات الشبكات وفيزياء البندول البسيط، ويعيد رسم الشبكة المشوهة بحجم الإخراج، بينما لا تُدعم الرسوم المتحركة المضمنة في النموذج وإكساءات BC7.

## رمز QR

استخدم `<QrCode>` لإدراج رمز QR حاد وقابل للمسح وفق معيار ISO/IEC 18004 مباشرةً في المشهد، أو [`Texture.qr_code`](../graphics/textures.md#creating-and-loading-textures) لتوليده كـ `Texture` للتركيب أو المرشحات أو المواد ثلاثية الأبعاد.

```ebi-demo-open
mut hue = 220deg
sig accent = Oklch(0.32, 0.14, hue)
let qr = <QrCode data="https://shrimply.dev" ec="H" dark={accent} light="light1"
    width={148pt} rounded-lg x_align={Align.Center} y_align={Align.Center}/>

qr
animate(hue, to=340deg, duration=1.8s, ease="smootherstep")
animate(hue, to=220deg, duration=1.8s, ease="smootherstep")
```

```ebi-signature
QrCode(
    data: String,
    ec: "L" | "M" | "Q" | "H" = "M",
    quiet_zone: Number = 4,
    dark: Color = Color("#000000"),
    light: Color = Color("#ffffff"),
    module_size: Number = 1,
    version?: Number,
    mask?: Number,
    boost_ec: Bool = false,
    fit: "contain" | "fill" | "cover" = "contain"
): Element
```

| `ec` | قدرة الاسترداد | الاستخدام المعتاد |
| --- | --- | --- |
| `"L"` | ~7% | أصغر رمز ممكن عندما يكون تباين الطباعة أو العرض واضحًا. |
| `"M"` | ~15% (افتراضي) | توازن عام بين الكثافة والمرونة. |
| `"Q"` | ~25% | تحمّل أعلى للتشويش أو أحجام الشاشات الصغيرة. |
| `"H"` | ~30% | أقصى تكرار للبيانات، مفيد عند وضع شارة أو شعار في المنتصف. |

- يحدّد `quiet_zone` عرض الإطار الفاتح بعدد الوحدات (الافتراضي `4`، و`0` بلا إطار).
- يقبل `dark` و`light` أي `Color` (أو اختصارًا نصيًا للون مثل `dark="blue5"` و`light="transparent"` في وسوم XML).
- يحدّد `module_size` حجم كل وحدة مربّعة بالبكسل (الافتراضي `1`، ما يتيح تحجيمًا حادًا عبر أخذ العينات بأقرب جار).
- اترك `version` (`1..40`) و`mask` (`0..7`) من دون تحديد لاختيار أصغر حجم ممكن وأفضل قناع تلقائيًا؛ ومرّر `boost_ec=true` (أو `boost_ec` وحدها في الوسوم) لترقية تصحيح الأخطاء تلقائيًا ما دام يناسب الإصدار المختار.
- القيمة الافتراضية لـ `fit` هي `"contain"` كي تبقى الوحدات مربّعة داخل الحدود غير المربّعة.
- تقبل جميع خيارات QR الإشارات التفاعلية وتتشاطر ذاكرة التخزين المؤقت الخاصة بـ `Texture.qr_code`.
