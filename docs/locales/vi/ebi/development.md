# Phát triển Ebi

Từ thư mục gốc của kho lưu trữ, khởi tạo các mô-đun con biểu tượng và biên dịch
hoặc kiểm tra không gian làm việc Ebi:

```console
$ git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
$ make -C editor/crates/ebi build
$ make ebi-check
```

Để biên dịch trình phát WebAssembly trên trình duyệt vào
`editor/crates/ebi/target/web`, hãy cài đặt mục tiêu `wasm32-unknown-unknown`,
Clang, Bun và phiên bản `wasm-bindgen` được ghim trong `Cargo.lock`, sau đó chạy
`make -C editor/crates/ebi web`.

## Đồ họa và phông chữ đi kèm

Ebi đóng gói sẵn các bộ biểu tượng và phông chữ toán học của bên thứ ba theo
giấy phép mã nguồn mở tương ứng của chúng:

- **Microsoft Fluent UI System Icons** (MIT) — [Giấy phép Fluent UI System Icons](../_ebi/Fluent-LICENSE)
- **Google Material Symbols** (Apache 2.0) — [Giấy phép Material Symbols](../_ebi/Material-LICENSE)
- **RaTeX** (MIT) và **phông chữ toán học KaTeX** (SIL Open Font License 1.1) — xem [THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
