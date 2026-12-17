# المواد والتأثيرات

امنح عنصر [`Box`](../layout.md) تشطيباً فيزيائياً أو إجرائياً باستخدام `material=...`،
أو أضف تعديلات بكسل على GPU بعد التصيير إلى الطبقات المرئية باستخدام `effects=[...]`.

## خامات السطح

يقبل `Box` قيمة `Material` واحدة إلى جانب خصائص التخطيط والزوايا الخاصة به
(استخدم `corner_style="continuous"` للحصول على زوايا منحنية ناعمة):

```ebi-demo-open
fn<sig> sheen(ctx: ShaderContext, sig sweep: Number, shade: Color, shine: Color): Color {
    let light = max(0, 1 - 4 * abs(ctx.u - 0.45 * ctx.v - sweep))
    return Rgb(
        lerp(shade.to_rgb().red, shine.to_rgb().red, light),
        lerp(shade.to_rgb().green, shine.to_rgb().green, light),
        lerp(shade.to_rgb().blue, shine.to_rgb().blue, light),
    )
}

mut progress = 0.12
sig sweep = -0.42 + 1.46 * progress
let glass = Material.glass(blur=4pt, refraction=14pt, tint=Color("yellow1").alpha(24%))
let highlight = sheen(sweep=sweep, shade=Color("dark4"), shine=Color("blue1"))

<Box w-full h-full p-14 gap-10 flex-row items-center fill="dark4">
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Glass</Text>
        <Box w-full h-108 rounded-14 flex-row items-center justify-center fill="dark3" overflow="hidden">
            <Box absolute w-full h-full p-6 gap-5 flex-row>
                <Box flex-1 h-full rounded-3 fill="orange1"/>
                <Box flex-1 h-full rounded-3 fill="blue2"/>
                <Box flex-1 h-full rounded-3 fill="green1"/>
                <Box flex-1 h-full rounded-3 fill="purple2"/>
                <Box flex-1 h-full rounded-3 fill="yellow1"/>
            </Box>
            <Box w-76% h-66% rounded-18 corner_style="continuous" material={glass}/>
        </Box>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous"
            material={Material.marble(color=Color("green1"), vein=Color("green5"), contrast=0.65)}/>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader=highlight)}/>
    </Box>
</Box>

animate(progress, to=1, duration=1.8s, ease="linear")
wait(350ms)
```

| الخامة | المعاملات والسلوك |
| --- | --- |
| `Material.glass(blur?, refraction?, tint?)` | يكسر ويضبّب الرسم السابق في الطبقة نفسها، مع حافة مضاءة وشطف يستجيبان لسطوع الخلفية (`blur` و`refraction` بالنقاط؛ تحدد قناة ألفا في `tint` شدة الصبغة). |
| `Material.paper(color?, grain?, scale?, seed?)` | ألياف دقيقة وضوضاء تدرّج خافتة (`grain` ضمن `0..1`، و`scale` ضمن `0.01..100`). تتكرر قيم `seed` الصحيحة بشكل حتمي، بينما تمزج القيم الكسرية بسلاسة بين الأنماط المتجاورة. |
| `Material.eggshell(color?, grain?, scale?)` | تشطيب غير لامع محبّب مع تباين لوني ناعم أسفل الحبيبات، ويشارك معاملات `color` و`grain` و`scale` مع `paper`. |
| `Material.marble(color?, vein?, contrast?, scale?)` | حجر ذو عروق ناعمة (القيم الافتراضية لـ `color` و`vein` هي `light1` و`light5`؛ `contrast` ضمن `0..1` والقيمة الافتراضية `0.35`؛ `scale` ضمن `0.01..100`). |
| `Material.hatches(color?, density?, angle?, width?, crosshatch?, length?, roughness?)` | حزم متداخلة من ضربات الحبر تُرسم فوق `fill` الخاص بالصندوق (القيم الافتراضية: `50` ضربة لكل 100pt، بعرض `0.45pt`، حول زاوية `45deg`؛ `roughness` ضمن `0..1`؛ `crosshatch=false` يُبقي اتجاهاً رئيسياً واحداً). |
| `Material.shader(shader)` | يُقيّم [مظلّل بكسل ثنائي الأبعاد](shaders.md#2d-pixel-shaders) (`ShaderContext -> Color`) عبر سطح الصندوق، ويتحدّث مباشرة عند تغيّر معاملات `sig` المرتبطة. |

### الورق وقشر البيض والتهشير

تبقى تشطيبات السطح مثبّتة بعنصر `Box` الخاص بها أثناء انتقاله أو دورانه:

```ebi-demo-open
let blue = Color("blue1")
mut seed = 0
sig animated_paper = Material.paper(color=blue, seed=seed)
let ink = Color("dark4").alpha(72%)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Animated paper</Text>
        <Box w-full h-134 rounded-6 material={animated_paper}/>
    </Box>
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-134 rounded-6 material={Material.eggshell(color=blue)}/>
    </Box>
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-134 rounded-6 fill="light2" material={Material.hatches(color=ink)}/>
    </Box>
</Box>

animate(seed, to=2, duration=2.4s, ease="linear")
animate(seed, to=0, duration=2.4s, ease="linear")
```

## تأثيرات البكسل على GPU

مرّر ما يصل إلى ثماني قيم `Effect` داخل `effects=[...]` على عنصر [`Image`](../elements/media.md)،
أو [`Video`](../elements/media.md#video)، أو `Box` مدعوم بـ `Material`، أو طبقة
[`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry) كاملة. تعمل التأثيرات بترتيب
القائمة على GPU وتقبل إشارات حية:

```ebi-demo-open
let base = Material.marble(color=Color("blue1"), vein=Color("blue5"), contrast=0.75)
mut stops = 0

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Color correction</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.color_correction(exposure=stops, hue=40deg * stops)]}/>
    </Box>
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Duotone</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.duotone(shadow=Color("dark5"), highlight=Color("orange2"))]}/>
    </Box>
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Posterize</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.posterize(levels=5)]}/>
    </Box>
</Box>

animate(stops, to=1.1, duration=1.5s, ease="smootherstep")
animate(stops, to=0, duration=1.5s, ease="smootherstep")
```

| التأثير | المعاملات |
| --- | --- |
| `Effect.color_correction(...)` | `exposure` (بوقفة التعريض، الافتراضي `0`)، `gamma` (`1`)، `temperature`، `tint`، `brightness`، `contrast`، `hue` (`Angle`، الافتراضي `0deg`)، `saturation` (`1`)، `value` (`1`). |
| `Effect.invert(amount=1)` | يمزج نحو قنوات RGB المعكوسة (`0..1`). |
| `Effect.posterize(levels=6)` | يكمّي قنوات الألوان إلى نطاقات منفصلة. |
| `Effect.duotone(shadow, highlight)` | يربط السطوع بين قيمتَي `Color` طرفيّتين. |
| `Effect.threshold(threshold=0.5, low, high)` | يفصل البكسلات عند حدّ سطوع إلى لونَي `low` و`high`. |
| `Effect.channel_mixer(red, green, blue)` | يعيد تعيين قنوات إخراج RGB من قوائم أوزان ثلاثية العناصر `[r, g, b]`. |
