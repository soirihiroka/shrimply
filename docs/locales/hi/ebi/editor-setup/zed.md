# Zed

Zed एक्सटेंशन (`editor/crates/ebi/editors/zed`) stdio के माध्यम से सीधे
`shrimply ebi lsp` से जुड़ता है। कस्टम बाइनरी या प्रोजेक्ट को इंगित करने के लिए,
Zed के `settings.json` में जोड़ें:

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
        "arguments": ["ebi", "lsp", "--project", "/path/to/project.shrimp"]
      }
    }
  }
}
```

रिपॉजिटरी रूट से स्थानीय रूप से बिल्ड और इंस्टॉल करें:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```
