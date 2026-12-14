# تطوير المحرر

يتطلب بناء Shrimply من المصدر ما لا يقل عن **70 GB** من مساحة القرص الحرة (**ويُوصى بأكثر من 200 GB**). تعمل جميع أوامر Rust عبر ملف `Makefile` الجذري.

## نظام Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

يبني `make dev` تطبيق Shrimply ويشغّله ويسجّل المخرجات في `target/shrimply-dev.log`.

## بيئة Nix

يتطلب Nix 2.27+ (x86_64 Linux) ويستخدم [ذاكرة التخزين المؤقت الثنائية لـ CUDA على NixOS](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

شغّل `nix develop --accept-flake-config` للحصول على غلاف تطوير.

## بناء الويب

يتطلب هدف `wasm32-unknown-unknown`، وClang، وEmscripten، وBun، و`uv`، وواجهة سطر أوامر `wasm-bindgen` مطابقة لـ `Cargo.lock`:

```console
$ make dev-nori-web
```

يبني `make nori-web` الموقع الثابت في `target/nori-web/site` (قدّمه عبر HTTPS أو loopback في Chromium مع تفعيل WebGPU وFile System Access). يتحقق `make nori-web-check` من هدف المتصفح.

## تجاوزات الأدوات

- **Slang**: يُنزَّل أثناء البناء؛ عيّن `SLANG_LIBRARY_DIR` و`SLANG_INCLUDE_DIR` لاستخدام نسخة محلية.
- **أدوات SPIR-V**: عيّن `SPIRV_OPT` و`SPIRV_VAL` إذا كانت خارج `PATH`.
- **FFmpeg**: يبني `make linux-ffmpeg` نسخة FFmpeg المثبّتة من `external/ffmpeg`.

## الفحوصات وDocker

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

يتخطى `make check` فحوصات Python والتوثيق على macOS.

## أتمتة النوافذ وتجاوزات السمة

شغّل نسخة تصحيح الأخطاء مع `SHRIMPLY_NORI_INSPECT=1` (مرّر مسار مشروع لفتح نافذة محرر) وأرسل طلبات JSON مفصولة بأسطر جديدة عبر stdin (`wait_for`، و`snapshot`، و`click`، و`move`، و`drag`، و`scroll`، و`press`، و`type`، و`screenshot`، و`close`)؛ تصل الاستجابات على stdout مطابَقةً عبر `id`.

```json
{"id":0,"method":"wait_for","selector":"button.project-menu","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":4,"method":"close"}
```

تتجاوز متغيرات البيئة الاختيارية المظهر المحفوظ عند الإطلاق:

| المتغير | المثال | التأثير |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | يتجاوز نمط النافذة (`liquid-glass` على macOS، و`material-expressive` على Android، و`adwaita` في الأنظمة الأخرى). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | يتجاوز لون التمييز للسمة (وبذرة Material Expressive). |

## الترخيص

يرخّص Shrimply بموجب رخصة GNU General Public License، الإصدار 3 أو أحدث. للاطلاع على شروط حزم SDK الخاصة بوحدات GPU غير الحرة، وصيغ RAW للكاميرا، وFDK AAC، راجع [التراخيص](../licenses.md#nonfree-sdk-and-codec-terms)؛ ولإعداد عامل صيغ RAW للكاميرا، راجع [برامج الترميز غير الحرة](integrations/nonfree-codecs.md).
