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
{"id":0,"method":"wait_for","selector":"button.project-menu","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":4,"method":"close"}
```

| משתנה סביבה | דוגמה | השפעה |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | עוקף את סגנון החלונות (`liquid-glass` ב-macOS, `material-expressive` ב-Android, `adwaita` בשאר המערכות). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | עוקף את צבע ההדגשה של ערכת הנושא (ואת צבע הזרע של Material Expressive). |

## רישוי

Shrimply מורשית תחת הרישיון הציבורי הכללי של גנו (GNU General Public License),
גרסה 3 ומעלה. ראו [רישיונות](../licenses.md) לתנאים של GPU SDK לא-חופשיים,
Camera RAW, FDK AAC ומשקלי מודלים.
