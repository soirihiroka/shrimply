# Ebi विकास

रिपॉजिटरी रूट से, आइकन सबमॉड्यूल इनिशियलाइज़ करें और Ebi वर्कस्पेस को बिल्ड या
जाँचें:

```console
$ git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
$ make -C editor/crates/ebi build
$ make ebi-check
```

`editor/crates/ebi/target/web` में WebAssembly ब्राउज़र प्लेयर बिल्ड करने के लिए,
`wasm32-unknown-unknown` टारगेट, Clang, Bun और `Cargo.lock` में पिन किया गया
`wasm-bindgen` संस्करण इंस्टॉल करें, फिर `make -C editor/crates/ebi web` चलाएँ।

## बंडल किए गए आर्टवर्क और फ़ॉन्ट

Ebi अपने संबंधित ओपन-सोर्स लाइसेंस के तहत थर्ड-पार्टी आइकन कैटलॉग और गणित फ़ॉन्ट
बंडल करता है:

- **Microsoft Fluent UI System Icons** (MIT) — [Fluent UI System Icons लाइसेंस](../_ebi/Fluent-LICENSE)
- **Google Material Symbols** (Apache 2.0) — [Material Symbols लाइसेंस](../_ebi/Material-LICENSE)
- **RaTeX** (MIT) और **KaTeX गणित फ़ॉन्ट** (SIL Open Font License 1.1) — देखें [THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
