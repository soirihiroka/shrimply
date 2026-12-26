# الخامات

`Texture` هو مخزن مؤقت ثنائي الأبعاد غير قابل للتغيير للبكسلات، يمكنك إنشاؤه برمجيًا، أو تحميله من مسار محلي أو عنوان URL، أو توليده من رمز QR، أو توليفه على وحدة معالجة الرسوميات (GPU) باستخدام [مظلّل GPU](shaders.md#2d-pixel-shaders)، أو معالجته تفاعليًا باستخدام الإشارات، وعرضه في عنصر [`Image`](../elements/media.md).

```ebi-demo-open
let tile = Texture(size=[2,2], pixels=[Color("blue5"), Color("orange3"), Color("orange3"), Color("blue5")])
let texture = tile.resize(size=[24,24], filter="nearest").tile(size=[72,72])
mut hue = 0deg
sig processed = texture.hue(hue)
<Image src={texture} width={124pt} position={[-90pt,0pt]}/>
<Image src={processed} width={124pt} position={[90pt,0pt]}/>
animate(hue, to=120deg, duration=1.6s, ease="smootherstep")
animate(hue, to=0deg, duration=1.6s, ease="smootherstep")
```


## إنشاء الخامات وتحميلها

```ebi-signature
read<Texture>(path: String): Texture
Texture(size: List<Number, 2>, pixels?: List<Color>, fill?: Color): Texture
Texture.qr_code(data: String, ec: "L" | "M" | "Q" | "H" = "M", quiet_zone: Number = 4, dark: Color = Color("#000000"), light: Color = Color("#ffffff"), module_size: Number = 1, version?: Number, mask?: Number, boost_ec: Bool = false): Texture
```

يقبل `read<Texture>` إما مسارًا نسبيًا بالنسبة إلى ملف `.ebi` (مثل `"images/earth.jpg"`) أو عنوان HTTPS URL (في المتصفح، يجب أن يسمح الخادم بـ CORS). تنسيقات الصور النقطية المدعومة: PNG، وJPEG، وAVIF، وWebP، وHEIF/HEIC، وJPEG XL، وGIF، وBMP، وTIFF، وICO، وRadiance HDR، وOpenEXR، وDDS، وNetpbm (PBM، وPGM، وPPM، وPAM)، وFarbfeld، وTGA. تحمّل الصور المتحركة إطارها الافتراضي أو الأول.

مرّر `pixels` بترتيب الصفوف (row-major) أو `fill` للحصول على لون خالص (شفاف افتراضيًا).

```ebi
let photo = read<Texture>("images/earth.jpg")
<Image src={photo.grayscale()} width={170pt} height={170pt} fit="cover" rounded-lg/>
```

يرمّز `Texture.qr_code` نص UTF-8 في `Texture` لرمز QR قياسي وفق معيار ISO/IEC 18004. اختر `ec` (`"L"` أو `"M"` أو `"Q"` أو `"H"`)، وعدد وحدات إطار `quiet_zone` (الافتراضي `4`)، ولوني `dark`/`light`، واختياريًا قيمًا ثابتة لكل من `version` (`1..40`) و`mask` (`0..7`)، وخيار `boost_ec`. عند القيمة الافتراضية `module_size=1` يمثّل كل بكسل وحدة QR واحدة—بحيث تقرأ `.size()` و`.pixel([x, y])` الوحدات مباشرةً، ويحجّمه `<Image>` / [`<QrCode>`](../elements/media.md#qr-code) بوضوح حاد. زد `module_size` عند تركيب شارة في المنتصف أو تطبيق مرشحات البكسل:

```ebi
let qr = Texture.qr_code(
    "https://shrimply.dev",
    ec="H",
    dark=Color("#111111"),
    light=Color("#ffffff"),
    module_size=8,
)
let [w, h] = qr.size()
let badge = Texture(size=[40, 40], fill=Color("blue3"))
<Image src={qr.composite(over=badge, at=[(w - 40) / 2, (h - 40) / 2])} width={160pt} rounded-lg/>
```

## الهندسة والمرشحات

```ebi-signature
texture.size(): List<Number, 2>
texture.pixel(at: List<Number, 2>): Color
texture.sample(uv: List<Number, 2>, repeat_x: Bool = false): List<Number, 4>
texture.crop(min: List<Number, 2>, size: List<Number, 2>): Texture
texture.resize(size: List<Number, 2>, filter: "nearest" | "triangle" | "catmull-rom" | "gaussian" | "lanczos3" = "lanczos3"): Texture
texture.flip(axes: "x" | "y" | "xy" = "x"): Texture
texture.rotate(angle: Angle = 90deg, expand: Bool = true, filter: "nearest" | "triangle" = "triangle", fill: Color = Color("transparent")): Texture
texture.pad(size: List<Number, 2>, at?: List<Number, 2>, fill: Color = Color("transparent")): Texture
texture.tile(size: List<Number, 2>): Texture
texture.blur(radius: Number = 2): Texture
texture.sharpen(radius: Number = 2, amount: Number = 1, threshold: Number = 0): Texture
```

الإحداثيات بوحدة البكسل. يتطلب كل من `crop` و`pixel` أعدادًا صحيحة غير سالبة، ويقوم `pad` بالتوسيط افتراضيًا، ويكون التدوير باتجاه عقارب الساعة، وتعالج التصفية قناة ألفا في الإضاءة الخطية.

يستخدم `sample` إحداثيات معيارية بحيث يكون `[0, 0]` في أعلى اليسار، ويقوم بالاستيفاء الخطي الثنائي لقيم RGBA الخطية ذات قناة ألفا المستقيمة. يمكن لصور HDR إرجاع قيم RGB تتجاوز 1. اضبط `repeat_x=true` للالتفاف عبر درز الصورة البانورامية. يُقيّد الإحداثي العمودي عند الحافة. اربط الخامات كمعاملات في [مظلّل تجزئة الشبكة](shaders.md#3d-mesh-shaders) لأخذ عينات منها على GPU. يمكن لدالة التجزئة استخدام ما يصل إلى أربع خامات مختلفة.

مرّر إشارة لتحريك معاملات المرشح بمرور الوقت:

```ebi
let pattern = tile.resize(size=[12,12], filter="nearest").tile(size=[72,72])
mut radius = 0
sig filtered = pattern.blur(radius=radius)
<Image src={filtered} width={162pt}/>
animate(radius, to=4, duration=1.4s, ease="smootherstep")
```

## اللون والأقنعة والتركيب

```ebi-signature
texture.grayscale(): Texture
texture.invert(): Texture
texture.brightness(factor: Number = 1): Texture
texture.contrast(factor: Number = 1): Texture
texture.saturation(factor: Number = 1): Texture
texture.hue(angle: Angle): Texture
texture.blend(other: Texture, amount: Number = 0.5, space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab"): Texture
texture.composite(over: Texture, at: List<Number, 2> = [0, 0], mode: String = "normal", opacity: Number = 1): Texture
texture.mask(mask: Texture, channel: "alpha" | "luma" = "alpha"): Texture
texture.with_alpha(alpha: Number | Texture, channel: "alpha" | "luma" = "alpha"): Texture
texture.cutout(threshold: Number = 0.5): Texture
texture.draw(content: Element): Texture
```

- المعاملات غير سالبة (`1` يترك القناة دون تغيير).
- يتطلب `blend` أبعادًا متساوية ويستخدم نفس الفضاءات التي يستخدمها [`Color.mix`](../graphics.md#mixing-colors).
- يضرب `mask` قناة ألفا باستخدام خامة قناع بنفس الحجم (`channel="alpha"` أو `"luma"`)، ويستبدل `with_alpha` قناة ألفا، بينما ينتج `cutout` قناة ألفا ثنائية.
- يركّب `composite` خامة بأي حجم عند إزاحة بكسل موقّعة ويقصّها ضمن الحدود الأساسية.
- يخبز `draw` لقطة `Element` ثنائية الأبعاد باستخدام مصيّر WebGPU الخاص بـ Ebi (استخدم الصور النقطية أو أشكال Ebi بدلًا من ملفات SVG، وأعطِ `ShaderTexture` قيمة `size` صريحة):

```ebi
let mask = Texture(size=[96,96]).draw(
    <Box w-54 h-54 rounded-full fill="white" x_align={Align.Center} y_align={Align.Center}/>
)
let accent = Texture(size=[24,24], fill=Color("orange3")).with_alpha(alpha=0.8)
let layered = pattern.mask(mask=mask).composite(over=accent, at=[56,56])
```

جميع دوال `Texture` تُرجع قيمًا غير قابلة للتغيير وتقبل الإشارات. لعرض الصور وملفات SVG ومقاطع الفيديو وعناصر `<QrCode>` وتأثيرات `Effect` لكل طبقة على GPU، راجع [الصورة والفيديو](../elements/media.md).
