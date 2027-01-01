# VS Code

VS Code एक्सटेंशन (`editor/crates/ebi/editors/vscode`) `.ebi` सिंटैक्स हाइलाइटिंग प्रदान करता है और `shrimply ebi lsp` से जुड़ता है। अविश्वसनीय वर्कस्पेस में यह एक्सटेंशन अक्षम रहता है।

## सेटअप

VSIX को स्थानीय रूप से बिल्ड और इंस्टॉल करें:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```

[Shrimply CLI](../../editor/cli.md) इंस्टॉल करें या स्टैंडअलोन `ebi-lsp` को `PATH` में रखें; [लैंग्वेज सर्वर](language-server.md) देखें।

## कॉन्फ़िगरेशन और संपादन

- स्पष्ट `: Type` एनोटेशन सम्मिलित करने के लिए किसी अनुमानित टाइप इनले हिंट पर डबल-क्लिक करें।
- निष्पादन योग्य पाथ को ओवरराइड करने के लिए `ebi.server.path` सेट करें, या किसी प्रोजेक्ट संदर्भ को पिन करने के लिए `ebi.server.arguments` (जैसे `["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]`) सेट करें, और फिर VS Code विंडो को रीलोड करें।
