# תרומה לפרויקט

קראו את [תנאי התרומה](https://github.com/soirihiroka/shrimply/blob/main/CONTRIBUTING.md)
לפני שליחת שינוי.

## תיעוד

התיעוד משתמש בגרסת Bun המקובעת ב-`docs/package.json`. התקינו את Rust
באמצעות rustup והתקינו את Clang עבור סביבת ההתנסות של Ebi. תהליך הבנייה מתקין
את יעד ה-WebAssembly של Rust ומוריד את כלי ה-CLI המקובע של wasm-bindgen בעת
הצורך ב-Linux וב-macOS.

משורש המאגר, משכו את האייקונים המשמשים את התיעוד.

```console
$ git submodule update --init external/adwaita-icon-theme external/icon-development-kit
```

מתוך `docs/`, הריצו `bun install --frozen-lockfile` ו-`bun run dev` עבור
תצוגה מקדימה חיה. משורש המאגר, `make docs-check` מאמת
קישורים ועוגנים ובונה את `docs/build/`.

עבור Cloudflare Pages, השתמשו בשורש המאגר, ב-`make docs` כפקודת הבנייה,
וב-`docs/build` כתיקיית הפלט.
