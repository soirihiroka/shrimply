# VS Code

Tiện ích mở rộng VS Code (`editor/crates/ebi/editors/vscode`) cung cấp tô sáng
cú pháp TextMate cho `.ebi` và kết nối tới `shrimply ebi lsp`.

* Nhấp đúp vào gợi ý nội tuyến kiểu dữ liệu suy diễn để chèn chú thích tường minh
  `: Type`.
* Đặt `ebi.server.path` để ghi đè đường dẫn tệp thực thi, hoặc
  `ebi.server.arguments` (ví dụ
  `["ebi", "lsp", "--project", "/path/to/project.shrimp"]`) để ghim ngữ cảnh
  một dự án cố định. Tải lại cửa sổ VS Code sau khi thay đổi cài đặt máy chủ.
* Tiện ích mở rộng bị tắt trong các không gian làm việc chưa được tin cậy.

Để đóng gói và cài đặt tệp VSIX cục bộ:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```
