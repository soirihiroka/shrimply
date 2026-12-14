# المساهمة

اقرأ [شروط المساهمة](https://github.com/soirihiroka/shrimply/blob/main/CONTRIBUTING.md) قبل إرسال أي تغيير.

## التوثيق

يستخدم التوثيق إصدار Bun المثبّت في `docs/package.json`. ثبّت Rust عبر rustup وثبّت Clang لتشغيل ساحة تجربة Ebi. يثبّت البناء هدف Rust WebAssembly وينزّل أداة wasm-bindgen CLI بالإصدار المحدد عند الحاجة على نظامي Linux وmacOS.

من جذر المستودع، اجلب الأيقونات المستخدمة في التوثيق.

```console
$ git submodule update --init external/adwaita-icon-theme external/icon-development-kit
```

من المجلد `docs/`، شغّل `bun install --frozen-lockfile` و`bun run dev` للمعاينة المباشرة. ومن جذر المستودع، يتحقق `make docs-check` من الروابط والمراسي ويبني `docs/build/`.

بالنسبة إلى Cloudflare Pages، استخدم جذر المستودع، و`make docs` كأمر البناء، و`docs/build` كمجلد الإخراج.
