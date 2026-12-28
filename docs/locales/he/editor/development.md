# פיתוח העורך

בניית Shrimply מקוד מקור דורשת לפחות **70 GB** של שטח דיסק פנוי (**מומלץ
200 GB+**). הריצו את כל משימות הבנייה והבדיקה של Rust דרך ה-`Makefile` בשורש
המאגר.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` בונה ומפעיל את Shrimply, ורושם לוגים אל `target/shrimply-dev.log`.

## Nix

דורש Nix 2.27+ על x86-64 Linux ומשתמש ב-[מטמון הבינאריים של CUDA ב-NixOS](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

הריצו `nix develop --accept-flake-config` לקבלת מעטפת פיתוח אינטראקטיבית.

## בנייה לדפדפן (Web)

דורש את יעד `wasm32-unknown-unknown`, Clang, Emscripten, Bun, `uv`, וגרסת
ה-CLI של `wasm-bindgen` המקובעת ב-`Cargo.lock`:

```console
$ git submodule update --init --recursive
$ make dev-nori-web
```

`make nori-web` בונה את האתר הסטטי אל `target/nori-web/site` (הגישו מעל HTTPS
או `localhost`; ראו [דפדפן (Web)](web.md) לאחסון ושימוש בדפדפן), ו-`make nori-web-check`
בודק את יעד הדפדפן.

## עקיפת כלים, בדיקות ו-Docker

- **Slang:** יורד אוטומטית בזמן הבנייה; הגדירו `SLANG_LIBRARY_DIR`
  ו-`SLANG_INCLUDE_DIR` כדי להשתמש בהתקנה מקומית.
- **כלי SPIR-V:** הגדירו `SPIRV_OPT` ו-`SPIRV_VAL` כאשר הם מחוץ ל-`PATH`.
- **FFmpeg:** הפקודה `make linux-ffmpeg` בונה את הגרסה המקובעת תחת
  `external/ffmpeg`.

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` מדלג על בדיקות Python ותיעוד ב-macOS.

## אוטומציית חלונות ועקיפת ערכת נושא

הפעילו בניית ניפוי שגיאות (debug) עם `SHRIMPLY_NORI_INSPECT=1` (העבירו נתיב
פרויקט כדי לפתוח חלון עורך) ושלחו פקודות JSON מופרדות בשורה חדשה ב-stdin
(`wait_for`, `snapshot`, `click`, `move`, `drag`, `scroll`, `press`, `type`,
`screenshot`, `close`); התגובות מגיעות ב-stdout בהתאמה לפי `id`:

```json
{"id":0,"method":"wait_for","selector":"preview","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":3,"method":"screenshot","crop":"preview","path":"/tmp/nori-preview.png"}
{"id":4,"method":"screenshot","crop":[16,48,280,120],"path":"/tmp/nori-detail.png"}
{"id":5,"method":"click","target":"button.project-menu"}
{"id":6,"method":"close"}
```

המתינו לתשובת `wait_for` לפני שליחת פקודות התלויות בכך שהעורך מוכן. השמיטו את `crop` כדי ללכוד את הפריים כולו. כדי ללכוד חלק ממנו, השתמשו במזהה צומת מתוך `snapshot` (כגון `preview`, `inspector` או `timeline`) או בגבולות `[x, y, width, height]` שלו בקואורדינטות חלון לוגיות. Ika לוכד את הפיקסלים המורכבים, כולל כל ממשק משתמש חופף. Nori מתחשב במרווח החלון ובקנה המידה של התצוגה, מעגל כלפי חוץ לפיקסלים שלמים וחותך לפריים. התשובה כוללת את הפיקסלים הפיזיים `origin`, `width` ו-`height`. חיתוך ריק או מחוץ למסך לחלוטין מחזיר שגיאה מבלי לכתוב קובץ.

| משתנה סביבה | דוגמה | השפעה |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | עוקף את סגנון החלונות (`liquid-glass` ב-macOS, `material-expressive` ב-Android, `adwaita` בשאר המערכות). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | עוקף את צבע ההדגשה של ערכת הנושא (ואת צבע הזרע של Material Expressive). |

## רישוי

Shrimply מורשית תחת הרישיון הציבורי הכללי של גנו (GNU General Public License),
גרסה 3 ומעלה. ראו [רישיונות](../licenses.md) לתנאים של GPU SDK לא-חופשיים,
Camera RAW, FDK AAC ומשקלי מודלים.
