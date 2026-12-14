# تطوير Ebi

من جذر المستودع، هيّئ الوحدات الفرعية للأيقونات وابنِ مساحة عمل Ebi أو تحقّق منها:

```console
$ git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
$ make -C editor/crates/ebi build
$ make ebi-check
```

لبناء مشغّل المتصفح بتقنية WebAssembly في المسار `editor/crates/ebi/target/web`، ثبّت الهدف `wasm32-unknown-unknown` وClang وBun وإصدار `wasm-bindgen` المثبّت في `Cargo.lock`، ثم شغّل `make -C editor/crates/ebi web`.

## الرسومات والخطوط المضمّنة

يضمّن Ebi فهارس أيقونات وخطوطًا رياضية من أطراف ثالثة بموجب تراخيصها مفتوحة المصدر المعنية:

- **Microsoft Fluent UI System Icons** (MIT) — [ترخيص Fluent UI System Icons](../_ebi/Fluent-LICENSE)
- **Google Material Symbols** (Apache 2.0) — [ترخيص Material Symbols](../_ebi/Material-LICENSE)
- **RaTeX** (MIT) و**خطوط KaTeX الرياضية** (SIL Open Font License 1.1) — راجع [THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
