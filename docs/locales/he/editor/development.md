# פיתוח העורך

בניית Shrimply מקוד מקור דורשת לפחות **70 GB** של שטח דיסק פנוי (**מומלץ 200 GB+**). כל פקודות Rust רצות דרך ה-`Makefile` בשורש המאגר.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` בונה ומפעיל את Shrimply וכותב לוגים אל `target/shrimply-dev.log`.

## Nix

דורש Nix 2.27+ (x86_64 Linux) ומשתמש ב-[מטמון הבינאריים של CUDA ב-NixOS](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

הריצו `nix develop --accept-flake-config` לקבלת מעטפת פיתוח.

## בנייה לדפדפן (Web)

דורש את יעד `wasm32-unknown-unknown`, Clang, Emscripten, Bun, `uv`, ו-CLI של `wasm-bindgen` התואם ל-`Cargo.lock`:

```console
$ make dev-nori-web
```

`make nori-web` בונה את האתר הסטטי ב-`target/nori-web/site` (הגישו מעל HTTPS או loopback ב-Chromium כאשר WebGPU ו-File System Access מופעלים). `make nori-web-check` בודק את יעד הדפדפן.

## עקיפת כלים

- **Slang**: יורד בזמן הבנייה; הגדירו `SLANG_LIBRARY_DIR` ו-`SLANG_INCLUDE_DIR` כדי להשתמש בעותק מקומי.
- **כלי SPIR-V**: הגדירו `SPIRV_OPT` ו-`SPIRV_VAL` אם אינם ב-`PATH`.
- **FFmpeg**: הפקודה `make linux-ffmpeg` בונה את גרסת ה-FFmpeg המקובעת מתוך `external/ffmpeg`.

## בדיקות ו-Docker

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` מדלג על בדיקות Python ותיעוד ב-macOS.

## אוטומציית חלונות ועקיפת ערכת נושא

הריצו בניית ניפוי שגיאות (debug) עם `SHRIMPLY_NORI_INSPECT=1` (העבירו נתיב פרויקט כדי לפתוח חלון עורך) ושלחו בקשות JSON מופרדות בשורה חדשה ב-stdin (`wait_for`, `snapshot`, `click`, `move`, `drag`, `scroll`, `press`, `type`, `screenshot`, `close`); התגובות מגיעות ב-stdout בהתאמה לפי `id`.

```json
{"id":0,"method":"wait_for","selector":"button.project-menu","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":4,"method":"close"}
```

משתני סביבה אופציונליים עוקפים את המראה השמור בעת ההפעלה:

| משתנה | דוגמה | השפעה |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | עוקף את סגנון החלונות (`liquid-glass` ב-macOS, `material-expressive` ב-Android, `adwaita` בשאר המערכות). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | עוקף את צבע ההדגשה של ערכת הנושא (ואת צבע הזרע של Material Expressive). |

## רישוי

Shrimply מורשית תחת הרישיון הציבורי הכללי של גנו (GNU General Public License), גרסה 3 ומעלה. לתנאי GPU SDK לא-חופשיים, Camera RAW ו-FDK AAC, ראו [רישיונות](../licenses.md#nonfree-sdk-and-codec-terms); להוראות הגדרה של עובד Camera RAW, ראו [קודקים לא-חופשיים](integrations/nonfree-codecs.md).
