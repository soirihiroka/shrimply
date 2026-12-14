# Zed

Tiện ích mở rộng Zed (`editor/crates/ebi/editors/zed`) kết nối trực tiếp tới
`shrimply ebi lsp` qua stdio. Để trỏ tới tệp thực thi hoặc dự án tùy chỉnh, thêm
vào tệp `settings.json` của Zed:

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

Biên dịch và cài đặt cục bộ từ thư mục gốc của kho lưu trữ:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```
