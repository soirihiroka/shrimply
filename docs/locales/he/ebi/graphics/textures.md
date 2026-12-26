# טקסטורות

`Texture` הוא מאגר פיקסלים דו-ממדי בלתי ניתן לשינוי שניתן ליצור מקוד, לטעון
מנתיב מקומי או מכתובת URL, להפיק מקוד QR, לסנתז ב-GPU באמצעות
[שיידר GPU](shaders.md#2d-pixel-shaders), לעבד באופן ריאקטיבי עם סיגנלים,
ולהציג בתוך אלמנט [`Image`](../elements/media.md).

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


## יצירה וטעינה של טקסטורות

```ebi-signature
read<Texture>(path: String): Texture
Texture(size: List<Number, 2>, pixels?: List<Color>, fill?: Color): Texture
Texture.qr_code(data: String, ec: "L" | "M" | "Q" | "H" = "M", quiet_zone: Number = 4, dark: Color = Color("#000000"), light: Color = Color("#ffffff"), module_size: Number = 1, version?: Number, mask?: Number, boost_ec: Bool = false): Texture
```

`read<Texture>` מקבל נתיב יחסי לקובץ ה-`.ebi` (כגון `"images/earth.jpg"`) או
כתובת HTTPS (בדפדפן, השרת חייב לאפשר CORS). פורמטים נתמכים של מפות סיביות: PNG, JPEG, AVIF, WebP, HEIF/HEIC, JPEG XL, GIF,
BMP, TIFF, ICO, Radiance HDR, OpenEXR, DDS, Netpbm (PBM, PGM, PPM, PAM),
Farbfeld ו-TGA. תמונות מונפשות טוענות את הפריים הראשון או את פריים ברירת
המחדל שלהן.

העבירו `pixels` בסדר שורות (row-major) או `fill` לצבע אחיד (שקוף
כברירת מחדל).

```ebi
let photo = read<Texture>("images/earth.jpg")
<Image src={photo.grayscale()} width={170pt} height={170pt} fit="cover" rounded-lg/>
```

`Texture.qr_code` מקודד טקסט UTF-8 אל `Texture` של קוד QR תקני לפי ISO/IEC 18004.
בחרו את `ec` (`"L"`, `"M"`, `"Q"` או `"H"`), את מודולי השוליים `quiet_zone`
(ברירת מחדל `4`), את הצבעים `dark`/`light`, ערכים קבועים אופציונליים עבור
`version` (`1..40`) ו-`mask` (`0..7`), ואת `boost_ec`. בברירת המחדל
`module_size=1`, כל פיקסל הוא מודול QR אחד — כך ש-`.size()` ו-`.pixel([x, y])`
קוראים מודולים ישירות, ו-`<Image>` / [`<QrCode>`](../elements/media.md#qr-code)
מגדילים אותו בחדות. הגדילו את `module_size` בעת הרכבת תג מרכזי או החלת מסנני
פיקסלים:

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

## גאומטריה ומסננים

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

הקואורדינטות הן בפיקסלים. `crop` ו-`pixel` דורשים מספרים שלמים אי-שליליים,
`pad` ממרכז כברירת מחדל, סיבוב מתבצע בכיוון השעון, והסינון מעבד אלפא באור
ליניארי.

`sample` משתמש בקואורדינטות מנורמלות שבהן `[0, 0]` הוא בפינה השמאלית העליונה,
ומבצע אינטרפולציה ביליניארית על RGBA ליניארי עם אלפא ישיר (straight-alpha).
תמונות HDR יכולות להחזיר ערכי RGB מעל 1. הגדירו `repeat_x=true` כדי לעטוף
סביב תפר של תמונה פנורמית. הקואורדינטה האנכית נחתכת לקצה. קשרו טקסטורות
כפרמטרים ל[שיידר fragment של רשת](shaders.md#3d-mesh-shaders) כדי
לדגום אותן ב-GPU. פונקציית fragment יכולה להשתמש בעד ארבע טקסטורות שונות.

העבירו סיגנל כדי להנפיש פרמטרים של מסנן לאורך זמן:

```ebi
let pattern = tile.resize(size=[12,12], filter="nearest").tile(size=[72,72])
mut radius = 0
sig filtered = pattern.blur(radius=radius)
<Image src={filtered} width={162pt}/>
animate(radius, to=4, duration=1.4s, ease="smootherstep")
```

## צבע, מסכות והרכבה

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

- הגורמים הם אי-שליליים (`1` משאיר את הערוץ ללא שינוי).
- `blend` דורש ממדים זהים ומשתמש באותם מרחבים כמו
  [`Color.mix`](../graphics.md#mixing-colors).
- `mask` מכפיל את האלפא באמצעות טקסטורת מסכה באותו גודל (`channel="alpha"` או
  `"luma"`), `with_alpha` מחליף את האלפא, ו-`cutout` מפיק אלפא בינארי.
- `composite` מניח טקסטורה בכל גודל בהיסט פיקסלים מסומן וחותך אותה לגבולות
  הבסיס.
- `draw` אופה תמונת מצב של `Element` דו-ממדי באמצעות מנוע הרינדור WebGPU של
  Ebi (השתמשו במפות סיביות או בצורות של Ebi במקום קובצי SVG, ותנו ל-
  `ShaderTexture` פרמטר `size` מפורש):

```ebi
let mask = Texture(size=[96,96]).draw(
    <Box w-54 h-54 rounded-full fill="white" x_align={Align.Center} y_align={Align.Center}/>
)
let accent = Texture(size=[24,24], fill=Color("orange3")).with_alpha(alpha=0.8)
let layered = pattern.mask(mask=mask).composite(over=accent, at=[56,56])
```

כל המתודות של `Texture` מחזירות ערכים בלתי ניתנים לשינוי ומקבלות סיגנלים.
להצגת תמונות, קובצי SVG, סרטונים, אלמנטי `<QrCode>` ואפקטי `Effect` לכל שכבה
על GPU, ראו [תמונה ווידאו](../elements/media.md).
