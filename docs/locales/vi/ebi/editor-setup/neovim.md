# Neovim

Tích hợp Neovim hỗ trợ các tệp `.ebi` và `.sanim` cũ. Tích hợp này sử dụng
Neovim 0.11 trở lên cùng ứng dụng khách LSP tích hợp sẵn của nó.

## Thiết lập

Sao chép (clone) kho lưu trữ Shrimply và thêm đoạn sau vào `init.lua`, dùng
đường dẫn tuyệt đối tới thư mục mã nguồn của bạn.

```lua
vim.opt.runtimepath:prepend('/path/to/shrimply/editor/crates/ebi/editors/neovim')
vim.lsp.enable('ebi')
```

Đặt các dòng này trước bất kỳ lệnh `filetype on` hoặc
`filetype plugin indent on` tường minh nào trong `init.lua`.

Cài đặt [Shrimply CLI](../../editor/cli.md) hoặc đặt bản `ebi-lsp` độc lập vào
`PATH`. Xem [Thiết lập máy chủ ngôn ngữ](language-server.md) để biết lệnh biên
dịch bản độc lập và tính năng xem giá trị dự án trực tiếp. Mở một tệp Ebi và
chạy `:checkhealth vim.lsp` để kiểm tra xem máy chủ đã gắn kết hay chưa.

Để ghi đè lệnh khởi chạy, thêm đoạn sau trước `vim.lsp.enable('ebi')`. Bỏ qua
`--project` và đường dẫn của nó để Shrimply tự phát hiện dự án từ từng tệp đã lưu.

```lua
vim.lsp.config('ebi', {
  cmd = { '/path/to/shrimply', 'ebi', 'lsp', '--project', '/path/to/project.shrimplydb' },
})
```

Với tệp thực thi độc lập ở vị trí tùy chỉnh, dùng
`cmd = { '/path/to/ebi-lsp' }`.

## Soạn thảo

Các vùng đệm Ebi dùng chú thích `#` và thụt lề 4 dấu cách. Máy chủ ngôn ngữ
cung cấp tô sáng ngữ nghĩa và chẩn đoán lỗi. Nhấn `K` để xem thông tin khi di
chuột hoặc `Ctrl-X Ctrl-O` trong chế độ Insert để hoàn thành mã. Dùng
`:lua vim.lsp.buf.definition()` để nhảy tới định nghĩa và
`:lua vim.lsp.buf.format()` để định dạng vùng đệm. Để hiển thị gợi ý kiểu dữ
liệu suy diễn cho vùng đệm hiện tại, chạy
`:lua vim.lsp.inlay_hint.enable(true, { bufnr = 0 })`.
