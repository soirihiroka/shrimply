# تطوير المحرر

يتطلب بناء Shrimply من المصدر ما لا يقل عن **70 GB** من مساحة القرص الحرة
(**ويُوصى بأكثر من 200 GB**). نفّذ جميع مهام البناء والتحقق الخاصة بـ Rust عبر
ملف `Makefile` الجذري.

## نظام Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

يبني `make dev` تطبيق Shrimply ويشغّله، مع تسجيل المخرجات في
`target/shrimply-dev.log`.

## بيئة Nix

يتطلب Nix 2.27+ على x86-64 Linux ويستخدم
[ذاكرة التخزين المؤقت الثنائية لـ CUDA على NixOS](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

شغّل `nix develop --accept-flake-config` للحصول على غلاف تطوير تفاعلي.

## بناء الويب

يتطلب هدف `wasm32-unknown-unknown`، وClang، وEmscripten، وBun، و`uv`، وإصدار
واجهة سطر أوامر `wasm-bindgen` المثبّت في `Cargo.lock`:

```console
$ git submodule update --init --recursive
$ make dev-nori-web
```

يبني `make nori-web` الموقع الثابت في `target/nori-web/site` (قدّمه عبر HTTPS أو
`localhost`؛ راجع [الويب](web.md) للتخزين والاستخدام في المتصفح)، ويتحقق
`make nori-web-check` من هدف المتصفح.

## تجاوزات الأدوات والفحوصات وDocker

- **Slang:** يُنزَّل تلقائيًا أثناء البناء؛ عيّن `SLANG_LIBRARY_DIR`
  و`SLANG_INCLUDE_DIR` لاستخدام تثبيت محلي.
- **أدوات SPIR-V:** عيّن `SPIRV_OPT` و`SPIRV_VAL` عندما تكون خارج `PATH`.
- **FFmpeg:** يبني `make linux-ffmpeg` النسخة المثبّتة من المستودع ضمن
  `external/ffmpeg`.

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

يتخطى `make check` فحوصات Python والتوثيق على macOS.

## أتمتة النوافذ وتجاوزات السمة

شغّل نسخة تصحيح أخطاء مع `SHRIMPLY_NORI_INSPECT=1` (مرّر مسار مشروع لفتح نافذة
محرر) وأرسل أوامر JSON مفصولة بأسطر جديدة عبر stdin (`wait_for`، و`snapshot`،
و`click`، و`move`، و`drag`، و`scroll`، و`press`، و`type`، و`screenshot`،
و`close`)؛ تصل الاستجابات على stdout مطابَقةً عبر `id`:

```json
{"id":0,"method":"wait_for","selector":"preview","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":3,"method":"screenshot","crop":"preview","path":"/tmp/nori-preview.png"}
{"id":4,"method":"screenshot","crop":[16,48,280,120],"path":"/tmp/nori-detail.png"}
{"id":5,"method":"click","target":"button.project-menu"}
{"id":6,"method":"close"}
```

انتظر رد `wait_for` قبل إصدار أوامر تعتمد على جاهزية المحرر. احذف `crop` لالتقاط الإطار كاملاً، ولاقتطاع جزء منه استخدم معرّف عقدة من `snapshot` (مثل `preview` أو `inspector` أو `timeline`) أو حدوده `[x, y, width, height]` بإحداثيات النافذة المنطقية. يلتقط Ika وحدات البكسل المركّبة بما في ذلك أي واجهة متداخلة، بينما يراعي Nori هوامش النافذة ومقياس العرض ويقرّب للخارج إلى بكسلات صحيحة ويقتطع إلى الإطار. يتضمن الرد `origin` و`width` و`height` بالبكسل الفعلي، ويُرجع الاقتطاع الفارغ أو الخارج عن الشاشة بالكامل خطأً دون كتابة ملف.

| متغير البيئة | المثال | التأثير |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | يتجاوز نمط النافذة (`liquid-glass` على macOS، و`material-expressive` على Android، و`adwaita` في الأنظمة الأخرى). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | يتجاوز لون التمييز للسمة (وبذرة Material Expressive). |

## الترخيص

يرخّص Shrimply بموجب رخصة GNU General Public License، الإصدار 3 أو أحدث. راجع
[التراخيص](../licenses.md) للاطلاع على شروط حزم SDK الخاصة بوحدات GPU غير الحرة،
وصيغ RAW للكاميرا، وFDK AAC، وأوزان النماذج.
