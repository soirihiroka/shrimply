# פיתוח Ebi

משורש המאגר, אתחלו את תת-מודולי הסמלים ובנו או בדקו את סביבת העבודה של Ebi:

```console
$ git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
$ make -C editor/crates/ebi build
$ make ebi-check
```

כדי לבנות את נגן הדפדפן מבוסס WebAssembly לתוך `editor/crates/ebi/target/web`, התקינו את היעד `wasm32-unknown-unknown`, את Clang, את Bun ואת גרסת `wasm-bindgen` המקובעת ב-`Cargo.lock`, ולאחר מכן הריצו `make -C editor/crates/ebi web`.

## גרפיקה וגופנים מובנים

Ebi מאגד קטלוגים של סמלים וגופנים מתמטיים מצד שלישי תחת רישיונות הקוד הפתוח שלהם:

- **Microsoft Fluent UI System Icons** (MIT) — [רישיון Fluent UI System Icons](../_ebi/Fluent-LICENSE)
- **Google Material Symbols** (Apache 2.0) — [רישיון Material Symbols](../_ebi/Material-LICENSE)
- **RaTeX** (MIT) ו-**KaTeX math fonts** (SIL Open Font License 1.1) — ראו [THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
