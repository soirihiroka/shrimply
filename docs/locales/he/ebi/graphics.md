# צבעים ומעברי צבע

Ebi מייצג צבעים במרחבי צבע תפיסתיים ובמרחבי תצוגה, וצובע אלמנטים בערכי `Color` אחידים או במילויי `LinearGradient` מרובי עצירות.

```ebi-demo-open
mut amount = 0
let warm = Color("orange3")
let cool = Color("blue3")
sig sample = warm.mix(other=cool, amount=amount, space="oklch")
bg(sample.with_lightness(0.25))

<Box w-full flex-row justify-center gap-12 y_align={Align.Center}>
    <Box w-76 h-76 rounded-lg fill={warm}/>
    <Box w-124 h-76 rounded-lg fill={sample}/>
    <Box w-76 h-76 rounded-lg fill={cool}/>
</Box>
animate(amount, to=1, duration=1.8s, ease="smootherstep")
animate(amount, to=0, duration=1.8s, ease="smootherstep")
```

## בנאי צבע

בחתימות שלהלן, `Gamut` מייצג `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` מקבל שמות מפלטת Adwaita (`blue1`–`blue5`, `green1`–`green5`, `yellow1`–`yellow5`, `orange1`–`orange5`, `red1`–`red5`, `purple1`–`purple5`, `brown1`–`brown5`, `light1`–`light5`, `dark1`–`dark5`), שמות צבעים של CSS, מחרוזות הקסדצימליות כגון `"#3584e4"`, ו-`"transparent"`. ערוצי RGB, רוויה (saturation), בהירות (lightness), ערך (value) ואלפא נמצאים בטווח `0..1`. ערכי `a`/`b` ב-OKLab הם מסומנים, כרומה היא אי-שלילית, וזוויות משתמשות ביחידות כגון `210deg`.

## ערבוב צבעים

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: Gamut = "chroma"
): Color
```

`amount` הוא החלק של `other` בטווח `0..1` (`0` מחזיר את `color`, `1` מחזיר את `other`).

| `space` | אינטרפולציה |
| --- | --- |
| `"oklab"` | בהירות תפיסתית וצירי צבע מנוגדים (ברירת מחדל). |
| `"oklch"` | בהירות תפיסתית, כרומה וגוון (`hue` בוחר את כיוון הקשת). |
| `"linear-rgb"` | ערוצי RGB פיזיקליים באור ליניארי. |
| `"srgb"` | ערוצי sRGB מקודדים לתצוגה. |

עבור תוצאות מחוץ לטווח הגאמוט, `gamut="chroma"` מפחית כרומה תוך שמירה על בהירות וגוון, `"clip"` קוטם ערוצי RGB, ו-`"error"` נכשל.

## התאמות והמרות

```ebi-signature
color.alpha(alpha: Number | Percent): Color
color.with_lightness(lightness: Number, gamut: Gamut = "chroma"): Color
color.with_chroma(chroma: Number, gamut: Gamut = "chroma"): Color
color.with_hue(hue: Angle, gamut: Gamut = "chroma"): Color
color.rotate_hue(angle: Angle, gamut: Gamut = "chroma"): Color
color.over(background: Color): Color
color.luminance(): Number
color.contrast(other: Color): Number
color.distance(other: Color): Number
```

- `alpha` (כינוי `with_alpha`) מקבל `0..1` או `0%..100%`.
- `with_lightness`, `with_chroma`, `with_hue` ו-`rotate_hue` פועלים ב-OKLCH.
- `over` מבצע הרכבה באור ליניארי; `luminance` מחזיר בהירות יחסית באור ליניארי; `contrast` מחזיר את יחס הניגודיות בין שני צבעים אטומים; `distance` מחזיר מרחק אוקלידי ב-OKLab (תוך התעלמות מאלפא).

המירו `Color` לרשומות ערוצים באמצעות `color.to_rgb()`, `color.to_hsl()`, `color.to_hsv()`, `color.to_oklab()`, או `color.to_oklch()`.

## מעברי צבע ליניאריים

אלמנטים המקבלים `fill` (`Box`, `Text`, `Path`, `Icon`) מקבלים גם `LinearGradient`, באמצעות כלי עזר בתגיות או באמצעות `fill={LinearGradient(...)}` מפורש.

```ebi-demo-open
mut angle = 25deg
sig animated = LinearGradient(
    angle=angle,
    stops=[
        {offset=0, color=Color("blue3")},
        {offset=0.55, color=Color("purple3")},
        {offset=1, color=Color("orange3")},
    ],
)

<Box w-94% flex-row gap-10 justify-center items-center x_align={Align.Center} y_align={Align.Center}>
    <Box flex-1 h-112 rounded-xl bg-linear-to-br from-purple3 via-blue3 via-35% to-green3
        flex-col items-center justify-center>
        <Text text-sm font_weight={650}>Utilities</Text>
    </Box>
    <Box flex-1 h-112 rounded-xl fill={animated}
        flex-col items-center justify-center>
        <Text text-sm font_weight={650}>Animated stops</Text>
    </Box>
    <Box flex-1 h-112 rounded-xl bg-linear-to-r from-orange3
        flex-col items-center justify-center border border-dark2>
        <Text text-sm font_weight={650}>Fade out</Text>
    </Box>
</Box>

animate(angle, to=385deg, duration=3.2s, ease="linear")
```

```ebi-signature
LinearGradient(
    from?: Color,
    to?: Color,
    angle: Angle = 0deg,
    stops?: List<{offset: Number, color: Color}>
): LinearGradient
```

- העבירו שתי נקודות קצה (`from` ו-`to`) או רשימה מסודרת של `stops` עם `offset` בטווח `0..1` (לא שניהם). `0deg` מצביע ימינה וגדל עם כיוון השעון (`90deg` מצביע מטה).
- בתגיות XML, שלבו כלי עזר אחד לכיוון (`bg-linear-to-{r,br,b,bl,l,tl,t,tr}` או `bg-gradient-to-*`) עם `from-COLOR`, `via-COLOR` אופציונלי ו-`to-COLOR` אופציונלי.
- מקמו עצירות באמצעות `from-N%`, `via-N%` ו-`to-N%` (`from <= via <= to`). השמטת `to-COLOR` דועכת בצורה חלקה לעותק שקוף של העצירה הקודמת. לא ניתן לשלב כלי עזר למעבר צבע עם `fill=` מפורש באותה תגית.
