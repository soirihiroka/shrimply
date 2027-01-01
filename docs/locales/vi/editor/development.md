# Phát triển Trình chỉnh sửa

Việc dựng Shrimply từ mã nguồn yêu cầu ít nhất **70 GB** dung lượng đĩa trống
(**khuyên dùng 200 GB trở lên**). Chạy mọi tác vụ dựng và kiểm tra Rust thông
qua `Makefile` ở thư mục gốc.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` dựng và khởi chạy Shrimply, đồng thời ghi nhật ký vào
`target/shrimply-dev.log`.

## Nix

Yêu cầu Nix 2.27+ trên Linux x86-64 và sử dụng
[bộ nhớ đệm nhị phân CUDA của NixOS](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Chạy `nix develop --accept-flake-config` để mở shell phát triển tương tác.

## Bản dựng web

Yêu cầu đích `wasm32-unknown-unknown`, Clang, Emscripten, Bun, `uv` và phiên bản
CLI `wasm-bindgen` được ghim trong `Cargo.lock`:

```console
$ git submodule update --init --recursive
$ make dev-nori-web
```

`make nori-web` dựng trang web tĩnh vào `target/nori-web/site` (phục vụ qua
HTTPS hoặc `localhost`; xem [Web](web.md) về lưu trữ và cách dùng trên trình
duyệt), và `make nori-web-check` kiểm tra đích trình duyệt.

## Ghi đè công cụ, kiểm tra và Docker

- **Slang:** Được tải xuống tự động trong quá trình dựng; đặt `SLANG_LIBRARY_DIR`
  và `SLANG_INCLUDE_DIR` để dùng bản cài đặt cục bộ.
- **Công cụ SPIR-V:** Đặt `SPIRV_OPT` và `SPIRV_VAL` khi nằm ngoài `PATH`.
- **FFmpeg:** `make linux-ffmpeg` dựng bản checkout đã ghim trong
  `external/ffmpeg`.

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` bỏ qua kiểm tra Python và tài liệu trên macOS.

## Tự động hóa cửa sổ và ghi đè chủ đề

Khởi chạy bản dựng debug với `SHRIMPLY_NORI_INSPECT=1` (truyền đường dẫn dự án
để mở cửa sổ trình chỉnh sửa) và gửi các lệnh JSON phân tách bằng dấu xuống dòng
qua stdin (`wait_for`, `snapshot`, `click`, `move`, `drag`, `scroll`, `press`,
`type`, `screenshot`, `close`); phản hồi trả về trên stdout khớp theo `id`:

```json
{"id":0,"method":"wait_for","selector":"preview","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":3,"method":"screenshot","crop":"preview","path":"/tmp/nori-preview.png"}
{"id":4,"method":"screenshot","crop":[16,48,280,120],"path":"/tmp/nori-detail.png"}
{"id":5,"method":"click","target":"button.project-menu"}
{"id":6,"method":"close"}
```

Chờ phản hồi `wait_for` trước khi gửi các lệnh phụ thuộc vào trạng thái sẵn sàng của trình chỉnh sửa. Bỏ qua `crop` để chụp toàn bộ khung hình. Để chụp một phần khung hình, hãy dùng ID nút từ `snapshot` (như `preview`, `inspector` hoặc `timeline`) hoặc giới hạn `[x, y, width, height]` theo tọa độ cửa sổ logic. Ika chụp các pixel đã tổng hợp, bao gồm cả giao diện chồng lên nhau. Nori tính đến phần lề cửa sổ và tỷ lệ hiển thị, làm tròn ra ngoài thành pixel nguyên và cắt theo khung hình. Phản hồi bao gồm `origin`, `width` và `height` theo pixel vật lý. Vùng cắt trống hoặc nằm hoàn toàn ngoài màn hình sẽ trả về lỗi mà không ghi tệp.

| Biến môi trường | Ví dụ | Tác dụng |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Ghi đè kiểu cửa sổ (`liquid-glass` trên macOS, `material-expressive` trên Android, `adwaita` trên các hệ điều hành khác). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Ghi đè màu nhấn của chủ đề (và màu hạt giống cho Material Expressive). |

## Giấy phép

Shrimply được cấp phép theo Giấy phép Công cộng GNU (GNU General Public License),
phiên bản 3 trở lên. Xem [Giấy phép](../licenses.md) để biết điều khoản về GPU
SDK không tự do, camera RAW, FDK AAC và trọng số mô hình.
