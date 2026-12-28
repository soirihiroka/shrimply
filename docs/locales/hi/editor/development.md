# एडिटर विकास

Shrimply को सोर्स से बिल्ड करने के लिए कम से कम **70 GB** खाली डिस्क स्पेस
(**200 GB+ अनुशंसित**) की आवश्यकता होती है। सभी Rust बिल्ड और जाँच कार्य रूट
`Makefile` के माध्यम से चलाएँ।

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` Shrimply को बिल्ड और लॉन्च करता है तथा `target/shrimply-dev.log` में
लॉग सहेजता है।

## Nix

इसके लिए x86-64 Linux पर Nix 2.27+ आवश्यक है और यह
[NixOS CUDA बाइनरी कैश](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache)
का उपयोग करता है:

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

इंटरैक्टिव विकास शेल के लिए `nix develop --accept-flake-config` चलाएँ।

## वेब बिल्ड

इसके लिए `wasm32-unknown-unknown` टारगेट, Clang, Emscripten, Bun, `uv`, और
`Cargo.lock` में पिन किया गया `wasm-bindgen` CLI संस्करण आवश्यक है:

```console
$ git submodule update --init --recursive
$ make dev-nori-web
```

`make nori-web` स्टैटिक साइट को `target/nori-web/site` में बिल्ड करता है (HTTPS
या `localhost` पर सर्व करें; ब्राउज़र स्टोरेज और उपयोग के लिए [वेब](web.md)
देखें), और `make nori-web-check` ब्राउज़र टारगेट की जाँच करता है।

## टूल ओवरराइड, जाँच और Docker

- **Slang:** बिल्ड के दौरान अपने-आप डाउनलोड होता है; लोकल इंस्टॉलेशन उपयोग करने
  के लिए `SLANG_LIBRARY_DIR` और `SLANG_INCLUDE_DIR` सेट करें।
- **SPIR-V टूल:** `PATH` से बाहर होने पर `SPIRV_OPT` और `SPIRV_VAL` सेट करें।
- **FFmpeg:** `make linux-ffmpeg` `external/ffmpeg` के अंतर्गत पिन किया गया
  चेकआउट बिल्ड करता है।

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` macOS पर Python और डॉक्यूमेंटेशन जाँच को छोड़ देता है।

## विंडो ऑटोमेशन और थीम ओवरराइड

`SHRIMPLY_NORI_INSPECT=1` के साथ डीबग बिल्ड लॉन्च करें (एडिटर विंडो खोलने के
लिए प्रोजेक्ट पथ पास करें) और stdin पर न्यूलाइन-सीमित JSON कमांड भेजें
(`wait_for`, `snapshot`, `click`, `move`, `drag`, `scroll`, `press`, `type`,
`screenshot`, `close`); उत्तर `id` द्वारा मिलान करके stdout पर आते हैं:

```json
{"id":0,"method":"wait_for","selector":"preview","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":3,"method":"screenshot","crop":"preview","path":"/tmp/nori-preview.png"}
{"id":4,"method":"screenshot","crop":[16,48,280,120],"path":"/tmp/nori-detail.png"}
{"id":5,"method":"click","target":"button.project-menu"}
{"id":6,"method":"close"}
```

एडिटर के तैयार होने पर निर्भर कमांड जारी करने से पहले `wait_for` उत्तर की प्रतीक्षा करें। पूरा फ़्रेम कैप्चर करने के लिए `crop` छोड़ दें। इसका एक भाग कैप्चर करने के लिए, `snapshot` से एक नोड ID (जैसे `preview`, `inspector` या `timeline`) या लॉजिकल विंडो निर्देशांकों में इसकी `[x, y, width, height]` सीमाओं का उपयोग करें। Ika किसी भी ओवरलैपिंग UI सहित कंपोज़िट किए गए पिक्सेल कैप्चर करता है। Nori विंडो इनसेट और डिस्प्ले स्केल को ध्यान में रखता है, बाहर की ओर पूर्ण पिक्सेल में राउंड करता है, और फ़्रेम पर क्लिप करता है। उत्तर में भौतिक पिक्सेल `origin`, `width` और `height` शामिल होते हैं। खाली या पूरी तरह से ऑफ़स्क्रीन क्रॉप फ़ाइल लिखे बिना त्रुटि लौटाता है।

| पर्यावरण चर | उदाहरण | प्रभाव |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | विंडो शैली को ओवरराइड करता है (macOS पर `liquid-glass`, Android पर `material-expressive`, अन्यत्र `adwaita`)। |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | थीम एक्सेंट रंग (और Material Expressive सीड) को ओवरराइड करता है। |

## लाइसेंसिंग

Shrimply GNU General Public License, संस्करण 3 या बाद के संस्करण के तहत
लाइसेंस प्राप्त है। गैर-मुक्त GPU SDK, कैमरा RAW, FDK AAC और मॉडल वेट्स की
शर्तों के लिए [लाइसेंस](../licenses.md) देखें।
