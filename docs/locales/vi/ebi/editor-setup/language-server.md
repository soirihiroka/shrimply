# Máy chủ ngôn ngữ

Các tích hợp cho VS Code, Zed và Neovim sẽ tìm
[Shrimply CLI](../../editor/cli.md) trên `PATH`, `~/.local/bin/shrimply` và
các vị trí ứng dụng tiêu chuẩn trên macOS trước khi dự phòng sang `ebi-lsp` độc
lập trên `PATH`.

## Xem giá trị dự án trực tiếp khi di chuột

Khi sử dụng `shrimply ebi lsp`, việc di chuột qua một đầu vào `reflect(...)`
trong tệp `.ebi` đã lưu sẽ hiển thị giá trị đã phân giải cho từng clip khớp
trong các phiên dự án Shrimply đang mở. Các dự án ở thư mục cha được tự động
phát hiện, hoặc bạn có thể truyền tường minh `--project /path/to/project.shrimplydb`.
Hãy lưu tệp đang chỉnh sửa để xem các giá trị trực tiếp.

## Các trình soạn thảo LSP khác

Bất kỳ trình soạn thảo nào có ứng dụng khách LSP stdio tiêu chuẩn đều có thể chạy
`shrimply ebi lsp` (hoặc bản `ebi-lsp` độc lập được biên dịch bằng
`make -C editor/crates/ebi lsp-build`).
