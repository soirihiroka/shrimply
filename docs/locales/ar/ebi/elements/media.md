# الصورة والفيديو

استخدم `<Image>` لعرض الصور النقطية أو ملفات SVG أو [الكساءات الإجرائية](../types/textures.md)، واستخدم `<Video>` لإضافة مقاطع الفيديو كطبقات في المشهد. يدعم كلاهما القص بزوايا دائرية، وأنماط `fit`، وتأثيرات GPU (`Effect`) لكل طبقة.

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

مرّر كائن `Texture` أو مسار صورة محليًا أو عنوان HTTPS إلى `src`. يدعم `<Image>` جميع [تنسيقات الصور النقطية التي يفك ترميزها `Texture`](../types/textures.md#creating-and-loading-textures) بالإضافة إلى مسارات وعناوين SVG.

- حدّد بُعدًا واحدًا (`width` أو `height`) للحفاظ على نسبة العرض إلى الارتفاع، أو حدّد البُعدين معًا مع `fit="cover"` للاقتصاص المتمركز.
- تقصّ خصائص الاستدارة (`radius` و`rounded-lg` و`rounded-full`) الصورة نفسها، بما في ذلك الكساءات وملفات SVG.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

لمعالجة وحدات البكسل مباشرة قبل العرض، حمّل أو أنشئ كائن [Texture](../types/textures.md)، أو صيّر كساءات إجرائية باستخدام [دالة GPU](../functions.md#gpu-functions).

## الفيديو

يبدأ تشغيل مقطع `<Video>` عند ظهور طبقته.

- يحدّد `offset` الطابع الزمني للبداية في المصدر.
- يضبط `rate` سرعة التشغيل (`1` للسرعة العادية، و`0.5` لنصف السرعة).
- يكرّر `loop=true` المقطع؛ وعند إيقاف التكرار، يثبت الإطار الأخير لبقية مدة الطبقة.
- يصيّر `Video` إطارات الفيديو فقط؛ أضف الصوت بشكل منفصل في Shrimply.
- استخدم مسارًا نسبيًا لملف `.ebi` للمقاطع المحلية. وتتطلب المقاطع البعيدة في المتصفح عنوان HTTPS قابلًا للبحث مع تفعيل CORS وإتاحة ترويسة `Content-Range`.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

## تأثيرات GPU

يشغّل `effects` قائمة من تأثيرات بكسل GPU بالترتيب بعد تصيير `Image` أو `Video` أو `Box` مدعوم بـ `Material`. طبّق تأثيرات البكسل على طبقة [`Scene3D`](scene-3d.md) بأكملها للحفاظ على ترتيب العمق.

```ebi
mut exposure = 0
<Image src={texture} width={60%}
    effects={[Effect.color_correction(exposure=exposure, saturation=0.8), Effect.posterize(levels=12)]}/>
animate(exposure, to=1, duration=1.4s, ease="smootherstep")
```

تشمل التأثيرات المتاحة `Effect.color_correction` (`exposure` بوحدات stops، و`hue` كزاوية، و`gamma`/`saturation`/`value` بقيمة افتراضية `1`)، و`invert`، و`posterize`، و`duotone`، و`threshold`، و`channel_mixer`.
