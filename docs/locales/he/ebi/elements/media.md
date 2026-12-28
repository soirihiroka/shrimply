# תמונה ווידאו

השתמשו ב-`<Image>` כדי להציג תמונות מפת סיביות, קובצי SVG, [טקסטורות](../graphics/textures.md) פרוצדורליות או [שיידרים דו-ממדיים לפיקסלים](../graphics/shaders.md#2d-pixel-shaders), ב-`<Video>` כדי לשלב קטעי וידאו כשכבות בתוך סצנה, וב-`<QrCode>` כדי לרנדר קודי QR סריקים בתקן ISO/IEC 18004. שלושתם תומכים בחיתוך פינות מעוגל, במצבי `fit` וב[אפקטי פיקסלים של GPU (`Effect`)](../graphics/materials-and-effects.md#gpu-pixel-effects) לכל שכבה.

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

[קטע פרח מ-MDN](https://github.com/mdn/shared-assets/tree/main/videos) ו[קטע דבורת בומבוס מאת Роман Рябенко, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## תמונה

העבירו אל `src` אובייקט `Texture`, קריאת `ShaderTexture(...)`, נתיב יחסי לקובץ ה-`.ebi` או כתובת HTTPS. הרכיב `<Image>` מקבל את כל [פורמטי מפת הסיביות ש-`Texture` מפענח](../graphics/textures.md#creating-and-loading-textures) וכן קובצי וכתובות SVG.

- הגדירו את `width` או את `height` כדי לשמור על יחס הגובה-רוחב, או הגדירו את שניהם עם `fit="cover"` לחיתוך ממורכז.
- עיגול פינות (`radius`, `rounded-lg`, `rounded-full`) חותך טקסטורות, תמונות מפת סיביות וקובצי SVG כאחד.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

### הנפשת חלק מ-SVG

מקדו מזהה `id` של אלמנט או קבוצת SVG הניתנים לציור (ללא `#`) באמצעות `part="needle"` כדי לרנדר רק תת-עץ זה, ובאמצעות `exclude="needle"` כדי לרנדר את כל השאר. שתי השכבות שומרות על ה-viewBox של ה-SVG, על טרנספורמציות האב, על מסכות ועל חיתוכים, ומסתובבות סביב מרכז מסגרת התמונה (כמו ב[קובץ ה-SVG של החוגה הזה](../../img/ebi-dial.svg)):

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

כל `<Image>` בוחר לכל היותר `id` ייחודי אחד בעץ הציור הראשי (מזהים בתוך `<defs>` או מזהים חסרים/כפולים נכשלים בשלב ההכנה).

## וידאו

שכבת `<Video>` מתחילה להתנגן כשהיא עולה על ציר הזמן:

- `offset` בוחר את חותמת הזמן ההתחלתית במדיית המקור.
- `rate` משנה את מהירות הניגון (`1` היא מהירות רגילה, `0.5` היא חצי מהירות).
- `loop=true` חוזר בלופ ברציפות; כאשר הערך `false`, הפריים האחרון נשמר קפוא.
- `<Video>` מרנדר פריימים חזותיים בלבד; מקמו את פסקול השמע ברצועת אודיו ב-Shrimply.
- קטעים מרוחקים בדפדפן דורשים כתובת HTTPS הניתנת לדילוג (seekable) עם CORS מאופשר וחשיפה של `Content-Range`.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

**Inochi2D**

מקמו קובץ `.inp` או `.inx` מקומי לצד קובץ ה-Ebi. השתמשו בשמות המדויקים של הפרמטרים וצומתי הפיזיקה מהריג שלכם. הדוגמה הבאה מסובבת את הראש, משחררת את כל מנהלי הפיזיקה ולאחר מכן מפעילה אותם מחדש.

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

הזמנים עוקבים אחר שעון הניגון של הרכיב. הערכים משתמשים בטווחי הפרמטרים של הריג. הגדירו את `y` לאפס עבור פרמטר חד-ממדי. כל רצועה מבצעת אינטרפולציה ליניארית מערך ברירת המחדל שלה ומחזיקה את הקיפריים האחרון שלה. הפיזיקה מתחילה מופעלת אלא אם תגדירו `physics={false}`. החליפו את `*` בשם מנהל כדי לשלוט רק באותו מנהל. המתג האחרון הרלוונטי מנצח. כשהוא מושבת, מנהל משאיר את פרמטר היעד שלו זמין להנפשה ישירה.

מנוע הרינדור תומך בטקסטורות PNG ו-TGA, חלקים, קומפוזיטים, קבוצות רשת ופיזיקת מטוטלת פשוטה. הוא מצייר מחדש את הרשת המעוותת בגודל הפלט. הנפשות מודל מוטמעות וטקסטורות BC7 אינן נתמכות.

## קוד QR

השתמשו ב-`<QrCode>` כדי למקם קוד QR חד וסריק בתקן ISO/IEC 18004 ישירות בתוך סצנה, או ב-[`Texture.qr_code`](../graphics/textures.md#creating-and-loading-textures) כדי ליצור אותו כ-`Texture` עבור הרכבה, מסננים או חומרים תלת-ממדיים.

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

| `ec` | יכולת שחזור | שימוש אופייני |
| --- | --- | --- |
| `"L"` | ~7% | הסמל הקטן ביותר כאשר הניגודיות בהדפסה או בתצוגה נקייה. |
| `"M"` | ~15% (ברירת מחדל) | איזון כללי בין צפיפות לעמידות. |
| `"Q"` | ~25% | סבילות גבוהה יותר לרעש או למסכים קטנים. |
| `"H"` | ~30% | יתירות מרבית, שימושית בעת הצבת תג או לוגו במרכז. |

- `quiet_zone` מגדיר את רוחב השוליים הבהירים במודולים (ברירת מחדל `4`, או `0` ללא שוליים).
- `dark` ו-`light` מקבלים כל `Color` (או קיצור מחרוזת צבע כגון `dark="blue5"` ו-`light="transparent"` בתגיות XML).
- `module_size` מגדיר את הגודל בפיקסלים של כל מודול ריבועי (ברירת מחדל `1`, שנמתח בחדות באמצעות דגימת שכן קרוב).
- השמיטו את `version` (`1..40`) ואת `mask` (`0..7`) לגודל מינימלי אוטומטי ולבחירת מסכה אופטימלית; העבירו `boost_ec=true` (או `boost_ec` בלבד בתגיות) כדי לשדרג אוטומטית את תיקון השגיאות כל עוד הוא נכנס בגרסה שנבחרה.
- ברירת המחדל של `fit` היא `"contain"`, כך שהמודולים נשארים ריבועיים בתוך גבולות שאינם ריבועיים.
- כל אפשרויות ה-QR מקבלות סיגנלים ריאקטיביים וחולקות את המטמון של `Texture.qr_code`.
