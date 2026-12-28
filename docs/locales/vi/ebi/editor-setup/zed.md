# Zed

Tiện ích mở rộng Zed (`editor/crates/ebi/editors/zed`) kết nối tới `shrimply ebi lsp` qua stdio.

## Cài đặt

Biên dịch và cài đặt tiện ích mở rộng từ thư mục gốc của kho lưu trữ:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```

Cài đặt [Shrimply CLI](../../editor/cli.md) hoặc đặt tệp thực thi độc lập `ebi-lsp` vào `PATH`; xem [Máy chủ ngôn ngữ](language-server.md).

## Cấu hình

Để trỏ tới tệp thực thi tùy chỉnh hoặc ghim ngữ cảnh dự án `.shrimplydb`, thêm vào tệp `settings.json` của Zed:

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
