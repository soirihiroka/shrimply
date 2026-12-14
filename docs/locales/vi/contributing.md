# Đóng góp

Hãy đọc [điều khoản đóng góp](https://github.com/soirihiroka/shrimply/blob/main/CONTRIBUTING.md)
trước khi gửi thay đổi.

## Tài liệu

Hệ thống tài liệu sử dụng phiên bản Bun được ghim trong `docs/package.json`. Cài đặt Rust
thông qua rustup và cài đặt Clang cho sân chơi tương tác Ebi. Quá trình dựng sẽ tự động cài đặt
đích WebAssembly của Rust và tải xuống công cụ CLI wasm-bindgen đã ghim khi
cần trên Linux và macOS.

Từ thư mục gốc của kho mã nguồn, hãy tải về các biểu tượng được tài liệu sử dụng.

```console
$ git submodule update --init external/adwaita-icon-theme external/icon-development-kit
```

Từ thư mục `docs/`, chạy `bun install --frozen-lockfile` và `bun run dev` để
xem trước trực tiếp. Từ thư mục gốc của kho mã nguồn, chạy `make docs-check` để kiểm tra
các liên kết cùng các neo và dựng vào `docs/build/`.

Đối với Cloudflare Pages, sử dụng thư mục gốc của kho mã nguồn, đặt `make docs` làm lệnh dựng
và `docs/build` làm thư mục đầu ra.
