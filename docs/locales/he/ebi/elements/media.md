# תמונה ווידאו

השתמשו ב-`<Image>` כדי להציג מפות סיביות (bitmaps), קובצי SVG או
[טקסטורות](../types/textures.md) פרוצדורליות, וב-`<Video>` כדי לשלב קטעי
וידאו בסצנה. שניהם תומכים בחיתוך פינות מעוגלות, מצבי `fit` ואפקטי GPU
(`Effect`) לכל שכבה.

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

[קטע הפרחים מתוך MDN](https://github.com/mdn/shared-assets/tree/main/videos) ו-[קטע דבורת הבומבוס מאת Роман Рябенко, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## תמונה

העבירו `Texture`, נתיב לתמונה מקומית או כתובת HTTPS אל `src`. `<Image>`
תומך בכל [פורמטי מפת הסיביות המפוענחים על ידי `Texture`](../types/textures.md#creating-and-loading-textures)
וכן בנתיבי ובכתובות SVG.

- הגדירו ממד אחד (`width` או `height`) כדי לשמור על יחס הגובה-רוחב, או הגדירו
  את שניהם עם `fit="cover"` לחיתוך ממורכז.
- עיגול פינות (`radius`, `rounded-lg`, `rounded-full`) חותך את התמונה עצמה,
  כולל טקסטורות וקובצי SVG.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

כדי לעבד פיקסלים ישירות לפני התצוגה, טענו או צרו
[טקסטורה](../types/textures.md), או רנדרו טקסטורות פרוצדורליות באמצעות
[פונקציית GPU](../functions.md#gpu-functions).

## וידאו

קטע `<Video>` מתחיל להתנגן כאשר השכבה שלו מופיעה.

- `offset` בוחר את נקודת הזמן ההתחלתית במקור.
- `rate` משנה את מהירות הניגון (`1` היא מהירות רגילה, `0.5` היא חצי מהירות).
- `loop=true` חוזר על הקטע בלולאה; כאשר הלולאה כבויה, הפריים האחרון נשאר מוצג
  למשך שאר זמן השכבה.
- `Video` מרנדר פריימי וידאו בלבד — הוסיפו שמע בנפרד ב-Shrimply.
- השתמשו בנתיב יחסי לקובץ ה-`.ebi` עבור קטעים מקומיים. קטעים מרוחקים בדפדפן
  דורשים כתובת HTTPS התומכת בדילוג (seekable) עם CORS מופעל וכותר
  `Content-Range` חשוף.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

## אפקטי GPU

`effects` מריץ רשימת אפקטי פיקסלים ב-GPU לפי הסדר לאחר רינדור של `Image`,
`Video` או `Box` מבוססת `Material`. החילו אפקטי פיקסלים על שכבת
[`Scene3D`](scene-3d.md) שלמה כדי לשמור על סדר העומק.

```ebi
mut exposure = 0
<Image src={texture} width={60%}
    effects={[Effect.color_correction(exposure=exposure, saturation=0.8), Effect.posterize(levels=12)]}/>
animate(exposure, to=1, duration=1.4s, ease="smootherstep")
```

האפקטים הזמינים כוללים את `Effect.color_correction` (`exposure` ב-stops,
`hue` כזווית, ו-`gamma`/`saturation`/`value` שברירת המחדל שלהם היא `1`),
`invert`, `posterize`, `duotone`, `threshold` ו-`channel_mixer`.
