# צבעים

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

דוגמית הצבע המרכזית נעה בין שני הצבעים הקבועים. אותו סיגנל מעניק לרקע את צבעו בבהירות נמוכה יותר. שנו את מרחב הערבוב ל-`"srgb"` או ל-`"oklab"` והשוו את נקודת האמצע.

## בנאים

בחתימות, `Gamut` הוא קיצור של `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` מקבל שמות Adwaita/CSS ומחרוזות צבע של CSS, כגון `"blue3"`,
`"#3584e4"` או `"transparent"`. ערכי RGB, רוויה (saturation), בהירות
(lightness), ערך (value) ואלפא נמצאים בטווח 0..1. ערכי `a`/`b` ב-OKLab הם
מסומנים; כרומה היא אי-שלילית. זוויות משתמשות ביחידות כגון `210deg`.

## ערבוב שני צבעים

קריאה על ערך `Color`:

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: "chroma" | "clip" | "error" = "chroma"
): Color
```

`amount` הוא החלק של `other`: `0` מחזיר את `color`, `1` מחזיר את `other`;
`0.5` מערבב באמצע הדרך. הערך חייב להיות בטווח 0..1.

`space` קובע כיצד מחושב צבע הביניים:

| ערך | משמעות |
| --- | --- |
| `"oklab"` | ערבוב בהירות תפיסתית וצירי צבע; ברירת המחדל. |
| `"oklch"` | ערבוב בהירות, כרומה וגוון; `hue` בוחר את המסלול הזוויתי. |
| `"linear-rgb"` | ערבוב ערוצי RGB באור ליניארי. |
| `"srgb"` | ערבוב ישיר של ערוצי RGB המקודדים לתצוגה. |

עבור צבעים מחוץ לטווח sRGB של התצוגה, `gamut="chroma"` מפחית כרומה תוך שמירה
על בהירות וגוון, `"clip"` קוטם ערוצי RGB, ו-`"error"` נכשל. אותה אפשרות חלה
גם על הבנאים וההתאמות של OKLab/OKLCH.

## התאמה ומדידה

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

`Color("blue1").alpha(50%)` מגדיר את האטימות למחצית. הארגומנט מקבל מספר מ-0
עד 1 או אחוז מ-0% עד 100%. `with_alpha` הוא כינוי (alias) זהה.

התאמות תפיסתיות משתמשות ב-OKLCH. `over` מבצע הרכבה באור ליניארי. `luminance`
מחזיר בהירות יחסית באור ליניארי; `contrast` מחזיר יחס ניגודיות ודורש צבעים
אטומים.
`distance` הוא מרחק אוקלידי ב-OKLab, ללא אלפא.

## המרות

כל מתודה מחזירה רשומה עם השדות המפורטים:

```ebi-signature
color.to_rgb(): {red: Number, green: Number, blue: Number, alpha: Number}
color.to_hsl(): {hue: Angle, saturation: Number, lightness: Number, alpha: Number}
color.to_hsv(): {hue: Angle, saturation: Number, value: Number, alpha: Number}
color.to_oklab(): {lightness: Number, a: Number, b: Number, alpha: Number}
color.to_oklch(): {lightness: Number, chroma: Number, hue: Angle, alpha: Number}
```

פעולות צבע מקבלות סיגנלים; ראו [משתנים](../variables.md). פלטות טקסטורה
משתמשות באותם כללי ערבוב; ראו [טקסטורות](textures.md).
