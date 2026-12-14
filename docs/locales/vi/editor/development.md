# Phát triển Trình chỉnh sửa

Việc dựng Shrimply từ mã nguồn yêu cầu ít nhất **70 GB** dung lượng đĩa trống (**khuyên dùng 200 GB trở lên**). Mọi lệnh Rust đều được chạy thông qua `Makefile` ở thư mục gốc.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` dựng và khởi chạy Shrimply, đồng thời ghi nhật ký vào `target/shrimply-dev.log`.

## Nix

Yêu cầu Nix 2.27+ (Linux x86_64) và sử dụng [bộ nhớ đệm nhị phân CUDA của NixOS](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Chạy `nix develop --accept-flake-config` để mở shell phát triển.

## Bản dựng web

Yêu cầu đích `wasm32-unknown-unknown`, Clang, Emscripten, Bun, `uv` và công cụ CLI `wasm-bindgen` khớp với `Cargo.lock`:

```console
$ make dev-nori-web
```

`make nori-web` dựng trang web tĩnh vào `target/nori-web/site` (phục vụ qua HTTPS hoặc loopback trên Chromium đã bật WebGPU và File System Access). `make nori-web-check` kiểm tra đích trình duyệt.

## Ghi đè công cụ

- **Slang**: được tải xuống trong quá trình dựng; đặt `SLANG_LIBRARY_DIR` và `SLANG_INCLUDE_DIR` để dùng bản cục bộ.
- **Công cụ SPIR-V**: đặt `SPIRV_OPT` và `SPIRV_VAL` nếu nằm ngoài `PATH`.
- **FFmpeg**: `make linux-ffmpeg` dựng phiên bản FFmpeg đã ghim từ `external/ffmpeg`.

## Kiểm tra và Docker

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` bỏ qua kiểm tra Python và tài liệu trên macOS.

## Tự động hóa cửa sổ và ghi đè chủ đề

Chạy bản dựng debug với `SHRIMPLY_NORI_INSPECT=1` (truyền đường dẫn dự án để mở cửa sổ trình chỉnh sửa) và gửi các yêu cầu JSON phân tách bằng dấu xuống dòng qua stdin (`wait_for`, `snapshot`, `click`, `move`, `drag`, `scroll`, `press`, `type`, `screenshot`, `close`); phản hồi trả về trên stdout khớp theo `id`.

```json
{"id":0,"method":"wait_for","selector":"button.project-menu","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":4,"method":"close"}
```

Các biến môi trường tùy chọn giúp ghi đè giao diện đã lưu khi khởi chạy:

| Biến | Ví dụ | Tác dụng |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Ghi đè kiểu cửa sổ (`liquid-glass` trên macOS, `material-expressive` trên Android, `adwaita` trên các hệ điều hành khác). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Ghi đè màu nhấn của chủ đề (và màu hạt giống cho Material Expressive). |

## Giấy phép

Shrimply được cấp phép theo Giấy phép Công cộng GNU (GNU General Public License), phiên bản 3 trở lên. Đối với điều khoản GPU SDK, camera RAW và FDK AAC không tự do, xem [Giấy phép](../licenses.md#nonfree-sdk-and-codec-terms); đối với thiết lập worker camera RAW, xem [Codec không tự do](integrations/nonfree-codecs.md).
