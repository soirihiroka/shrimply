# एडिटर विकास

Shrimply को सोर्स से बिल्ड करने के लिए कम से कम **70 GB** खाली डिस्क स्पेस (**200 GB+ अनुशंसित**) की आवश्यकता होती है। सभी Rust कमांड रूट `Makefile` के माध्यम से चलते हैं।

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` Shrimply को बिल्ड और लॉन्च करता है तथा `target/shrimply-dev.log` में लॉग सहेजता है।

## Nix

इसके लिए Nix 2.27+ (x86_64 Linux) आवश्यक है और यह [NixOS CUDA बाइनरी कैश](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache) का उपयोग करता है:

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

विकास शेल के लिए `nix develop --accept-flake-config` चलाएँ।

## वेब बिल्ड

इसके लिए `wasm32-unknown-unknown` टारगेट, Clang, Emscripten, Bun, `uv`, और `Cargo.lock` से मेल खाने वाला `wasm-bindgen` CLI आवश्यक है:

```console
$ make dev-nori-web
```

`make nori-web` स्टैटिक साइट को `target/nori-web/site` में बिल्ड करता है (WebGPU और File System Access सक्षम Chromium में HTTPS या लूपबैक पर सर्व करें)। `make nori-web-check` ब्राउज़र टारगेट की जाँच करता है।

## टूल ओवरराइड

- **Slang**: बिल्ड के दौरान डाउनलोड होता है; लोकल कॉपी उपयोग करने के लिए `SLANG_LIBRARY_DIR` और `SLANG_INCLUDE_DIR` सेट करें।
- **SPIR-V टूल**: यदि `PATH` से बाहर हों तो `SPIRV_OPT` और `SPIRV_VAL` सेट करें।
- **FFmpeg**: `make linux-ffmpeg` `external/ffmpeg` से पिन किया गया FFmpeg बिल्ड करता है।

## जाँच और Docker

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

macOS पर `make check` Python और दस्तावेज़ीकरण जाँच को छोड़ देता है।

## विंडो ऑटोमेशन और थीम ओवरराइड

`SHRIMPLY_NORI_INSPECT=1` के साथ डीबग बिल्ड चलाएँ (एडिटर विंडो खोलने के लिए प्रोजेक्ट पथ पास करें) और stdin पर न्यूलाइन-डीलिमिटेड JSON अनुरोध भेजें (`wait_for`, `snapshot`, `click`, `move`, `drag`, `scroll`, `press`, `type`, `screenshot`, `close`); प्रतिक्रियाएँ `id` से मिलान करके stdout पर आती हैं।

```json
{"id":0,"method":"wait_for","selector":"button.project-menu","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":4,"method":"close"}
```

वैकल्पिक एनवायरनमेंट वेरिएबल लॉन्च के समय सहेजे गए रूप-रंग को ओवरराइड करते हैं:

| वेरिएबल | उदाहरण | प्रभाव |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | विंडो स्टाइल को ओवरराइड करता है (macOS पर `liquid-glass`, Android पर `material-expressive`, अन्य जगहों पर `adwaita`)। |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | थीम एक्सेंट रंग (और Material Expressive सीड) को ओवरराइड करता है। |

## लाइसेंसिंग

Shrimply GNU General Public License, वर्ज़न 3 या बाद के संस्करण के तहत लाइसेंस प्राप्त है। नॉन-फ़्री GPU SDK, कैमरा RAW और FDK AAC शर्तों के लिए [लाइसेंस](../licenses.md#nonfree-sdk-and-codec-terms) देखें; कैमरा RAW वर्कर सेटअप के लिए [नॉन-फ़्री कोडेक](integrations/nonfree-codecs.md) देखें।
