# VS Code

VS Code एक्सटेंशन (`editor/crates/ebi/editors/vscode`) `.ebi` TextMate सिंटैक्स
हाइलाइटिंग प्रदान करता है और `shrimply ebi lsp` से जुड़ता है।

* स्पष्ट `: Type` एनोटेशन सम्मिलित करने के लिए किसी अनुमानित टाइप इनले हिंट पर
  डबल-क्लिक करें।
* निष्पादन योग्य पाथ को ओवरराइड करने के लिए `ebi.server.path` सेट करें, या किसी
  प्रोजेक्ट संदर्भ को पिन करने के लिए `ebi.server.arguments` (उदाहरण के लिए
  `["ebi", "lsp", "--project", "/path/to/project.shrimp"]`) सेट करें। सर्वर
  सेटिंग्स बदलने के बाद VS Code विंडो को रीलोड करें।
* अविश्वसनीय वर्कस्पेस में यह एक्सटेंशन अक्षम रहता है।

VSIX को स्थानीय रूप से बिल्ड और इंस्टॉल करने के लिए:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```
