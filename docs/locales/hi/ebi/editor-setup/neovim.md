# Neovim

Neovim इंटीग्रेशन `.ebi` और लेगेसी `.sanim` फ़ाइलों का समर्थन करता है। यह Neovim
0.11 या उसके बाद के संस्करण और इसके अंतर्निर्मित LSP क्लाइंट का उपयोग करता है।

## सेटअप

Shrimply रिपॉजिटरी क्लोन करें और अपने चेकआउट के निरपेक्ष पाथ का उपयोग करते हुए
इसे `init.lua` में जोड़ें।

```lua
vim.opt.runtimepath:prepend('/path/to/shrimply/editor/crates/ebi/editors/neovim')
vim.lsp.enable('ebi')
```

इन पंक्तियों को `init.lua` में किसी भी स्पष्ट `filetype on` या
`filetype plugin indent on` कमांड से पहले रखें।

[Shrimply CLI](../../editor/cli.md) इंस्टॉल करें या स्टैंडअलोन `ebi-lsp` को
`PATH` में रखें। स्टैंडअलोन बिल्ड कमांड और लाइव प्रोजेक्ट मानों के लिए
[लैंग्वेज सर्वर सेटअप](language-server.md) देखें। कोई Ebi फ़ाइल खोलें और यह देखने
के लिए `:checkhealth vim.lsp` चलाएँ कि सर्वर जुड़ा या नहीं।

कमांड को ओवरराइड करने के लिए, `vim.lsp.enable('ebi')` से पहले निम्नलिखित जोड़ें।
प्रत्येक सहेजी गई फ़ाइल से Shrimply को प्रोजेक्ट स्वतः खोजने देने के लिए
`--project` और उसका पाथ हटा दें।

```lua
vim.lsp.config('ebi', {
  cmd = { '/path/to/shrimply', 'ebi', 'lsp', '--project', '/path/to/project.shrimplydb' },
})
```

कस्टम स्थान पर स्थित स्टैंडअलोन निष्पादन योग्य फ़ाइल के लिए,
`cmd = { '/path/to/ebi-lsp' }` का उपयोग करें।

## संपादन

Ebi बफ़र `#` टिप्पणियों और चार-स्पेस इंडेंटेशन का उपयोग करते हैं। लैंग्वेज सर्वर
सिमेंटिक हाइलाइटिंग और डायग्नोस्टिक्स प्रदान करता है। होवर के लिए `K` दबाएँ या
पूर्णता (completion) के लिए Insert मोड में `Ctrl-X Ctrl-O` दबाएँ। परिभाषा पर जाने
के लिए `:lua vim.lsp.buf.definition()` और बफ़र को फ़ॉर्मैट करने के लिए
`:lua vim.lsp.buf.format()` का उपयोग करें। वर्तमान बफ़र के लिए अनुमानित टाइप हिंट
दिखाने के लिए `:lua vim.lsp.inlay_hint.enable(true, { bufnr = 0 })` चलाएँ।
