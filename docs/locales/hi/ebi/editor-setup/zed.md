# Zed

Zed एक्सटेंशन (`editor/crates/ebi/editors/zed`) stdio के माध्यम से `shrimply ebi lsp` से जुड़ता है।

## सेटअप

रिपॉज़िटरी रूट से एक्सटेंशन बिल्ड और इंस्टॉल करें:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```

[Shrimply CLI](../../editor/cli.md) इंस्टॉल करें या स्टैंडअलोन `ebi-lsp` को `PATH` में रखें; [लैंग्वेज सर्वर](language-server.md) देखें।

## कॉन्फ़िगरेशन

कस्टम निष्पादन योग्य फ़ाइल की ओर इंगित करने या `.shrimplydb` प्रोजेक्ट संदर्भ को पिन करने के लिए, Zed के `settings.json` में जोड़ें:

```json
{
  "languages": {
    "Ebi": {
      "language_servers": ["ebi-lsp"],
      "semantic_tokens": "full",
      "inlay_hints": { "enabled": true }
    }
  },
  "lsp": {
    "ebi-lsp": {
      "binary": {
        "path": "/absolute/path/to/shrimply",
        "arguments": ["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]
      }
    }
  }
}
```
