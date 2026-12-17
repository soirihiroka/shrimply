# חומרים ואפקטים

העניקו ל־[`Box`](../layout.md) גימור פיזיקלי או פרוצדורלי בעזרת `material=...`,
או הצמידו התאמות פיקסלים לאחר רינדור ב־GPU לשכבות חזותיות בעזרת `effects=[...]`.

## חומרי משטח

רכיב `Box` מקבל ערך `Material` אחד לצד מאפייני הפריסה והפינות שלו
(השתמשו ב־`corner_style="continuous"` לקבלת פינות מעוגלות חלקות מסוג squircle):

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

| חומר | פרמטרים והתנהגות |
| --- | --- |
| `Material.glass(blur?, refraction?, tint?)` | שובר ומטשטש ציורים קודמים באותה שכבה, עם שפה מוארת ושיפוע המגיבים לבהירות הרקע (`blur` ו־`refraction` בנקודות; ערך ה־alpha של `tint` קובע את עוצמת הגוון). |
| `Material.paper(color?, grain?, scale?, seed?)` | סיבים עדינים ורעש מעבר צבע עדין (`grain` בטווח `0..1`, `scale` בטווח `0.01..100`). ערכי `seed` שלמים חוזרים באופן דטרמיניסטי; ערכי `seed` שבריים ממזגים בהדרגה בין דפוסים שכנים. |
| `Material.eggshell(color?, grain?, scale?)` | גימור מט מגורען עם שונות טונלית רכה מתחת לגרעון, החולק את `color`, `grain` ו־`scale` עם `paper`. |
| `Material.marble(color?, vein?, contrast?, scale?)` | אבן עם עורקים רכים (`color` ו־`vein` מקבלים כברירת מחדל `light1` ו־`light5`; `contrast` בטווח `0..1`, ברירת מחדל `0.35`; `scale` בטווח `0.01..100`). |
| `Material.hatches(color?, density?, angle?, width?, crosshatch?, length?, roughness?)` | אלומות חופפות של משיכות דיו המצוירות מעל ה־`fill` של התיבה (ברירות מחדל: `50` משיכות לכל 100pt, רוחב `0.45pt`, סביב `45deg`; `roughness` בטווח `0..1`; `crosshatch=false` שומר על כיוון ראשי אחד). |
| `Material.shader(shader)` | מריץ [שיידר פיקסלים דו־ממדי](shaders.md#2d-pixel-shaders) (`ShaderContext -> Color`) על פני משטח התיבה ומתעדכן בזמן אמת כאשר ארגומנטי `sig` קשורים משתנים. |

### נייר, קליפת ביצה וקווקווים

גימורי משטח נשארים מעוגנים ל־`Box` שלהם כשהוא זז או מסתובב:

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

## אפקטי פיקסלים ב־GPU

העבירו עד שמונה ערכי `Effect` ב־`effects=[...]` על [`Image`](../elements/media.md),
[`Video`](../elements/media.md#video), `Box` עם `Material`, או שכבת
[`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry) שלמה. האפקטים רצים
בסדר הרשימה ב־GPU ומקבלים אותות חיים:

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

| אפקט | פרמטרים |
| --- | --- |
| `Effect.color_correction(...)` | `exposure` (סטופים, ברירת מחדל `0`), `gamma` (`1`), `temperature`, `tint`, `brightness`, `contrast`, `hue` (`Angle`, `0deg`), `saturation` (`1`), `value` (`1`). |
| `Effect.invert(amount=1)` | ממזג לכיוון ערוצי RGB הפוכים (`0..1`). |
| `Effect.posterize(levels=6)` | מכמת את ערוצי הצבע לרצועות בדידות. |
| `Effect.duotone(shadow, highlight)` | ממפה את הבהירות (luminance) בין שתי נקודות קצה מסוג `Color`. |
| `Effect.threshold(threshold=0.5, low, high)` | מפצל פיקסלים לפי סף בהירות לצבעי `low` ו־`high`. |
| `Effect.channel_mixer(red, green, blue)` | ממפה מחדש ערוצי פלט RGB מתוך רשימות משקלים של 3 איברים `[r, g, b]`. |
