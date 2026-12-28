# VS Code

Tiện ích mở rộng VS Code (`editor/crates/ebi/editors/vscode`) cung cấp tô sáng cú pháp cho `.ebi` và kết nối tới `shrimply ebi lsp`. Tiện ích mở rộng bị tắt trong các không gian làm việc chưa được tin cậy.

## Cài đặt

Đóng gói và cài đặt tệp VSIX cục bộ:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```

Cài đặt [Shrimply CLI](../../editor/cli.md) hoặc đặt tệp thực thi độc lập `ebi-lsp` vào `PATH`; xem [Máy chủ ngôn ngữ](language-server.md).

## Cấu hình và chỉnh sửa

- Nhấp đúp vào gợi ý nội tuyến kiểu dữ liệu suy diễn để chèn chú thích tường minh `: Type`.
- Đặt `ebi.server.path` để ghi đè đường dẫn tệp thực thi, hoặc `ebi.server.arguments` (chẳng hạn `["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]`) để ghim ngữ cảnh dự án, rồi tải lại cửa sổ VS Code.
