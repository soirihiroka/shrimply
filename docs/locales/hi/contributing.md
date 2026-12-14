# योगदान

कोई भी बदलाव सबमिट करने से पहले [योगदान की शर्तें](https://github.com/soirihiroka/shrimply/blob/main/CONTRIBUTING.md)
पढ़ें।

## दस्तावेज़ीकरण

दस्तावेज़ीकरण `docs/package.json` में पिन किए गए Bun वर्ज़न का उपयोग करता है।
Ebi प्लेग्राउंड के लिए rustup के माध्यम से Rust और Clang इंस्टॉल करें।
Linux और macOS पर आवश्यकता होने पर बिल्ड स्वतः ही Rust WebAssembly टारगेट
इंस्टॉल कर लेता है और पिन किया गया wasm-bindgen CLI डाउनलोड कर लेता है।

रिपॉज़िटरी रूट से, दस्तावेज़ीकरण में उपयोग होने वाले आइकन चेक आउट करें।

```console
$ git submodule update --init external/adwaita-icon-theme external/icon-development-kit
```

लाइव प्रीव्यू के लिए `docs/` से `bun install --frozen-lockfile` और `bun run dev`
चलाएँ। रिपॉज़िटरी रूट से, `make docs-check` लिंक और एंकर की जाँच करता है तथा
`docs/build/` बनाता है।

Cloudflare Pages के लिए, रिपॉज़िटरी रूट, बिल्ड कमांड के रूप में `make docs`
और आउटपुट डायरेक्टरी के रूप में `docs/build` का उपयोग करें।
