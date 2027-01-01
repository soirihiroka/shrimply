# CLI

[Trình cài đặt CLI trên máy tính](../editor/cli.md) cài đặt cả `ebi` và
`shrimply`. Bạn có thể chạy trực tiếp các công cụ Ebi bằng `ebi` hoặc thông qua
`shrimply ebi`. Tệp thực thi `ebi` độc lập cũng hỗ trợ các công cụ này.

```console
$ shrimply ebi check scene.ebi
$ shrimply ebi watch scene.ebi --output preview.png
$ shrimply ebi render scene.ebi --time 500ms --output frame.png
$ shrimply ebi render deck.ebi --page 2 --output slide-02.png
$ shrimply ebi pages deck.ebi --output slides/
$ shrimply ebi video scene.ebi --output animation.mp4
```

## Kịch bản và phiên tương tác

`ebi run FILE` in ra giá trị của biểu thức cuối cùng hoặc câu lệnh `return`
tường minh. Một điểm vào không trả về kết quả sẽ in `()`. Dùng `ebi run -` để
đọc từ đầu vào chuẩn (stdin), hoặc thêm `--json` để nhận kết quả có cấu trúc.

```console
$ printf 'let price = 12\nprice * 3\n' | ebi run -
36
$ ebi repl
```

Tại dấu nhắc Ebi, hãy nhập biểu thức hoặc định nghĩa hàm.

```ebi-repl
> let price = 12
> fn triple(value: Number): Number {
...     return value * 3
... }
> triple(price)
36
```

Trong REPL, nhấn Tab để tự động hoàn thành tên Ebi, thành viên và đối số có tên.
Dùng các phím mũi tên để chỉnh sửa dòng lệnh hoặc xem lại lịch sử phiên làm
việc. Các khối mã và lời gọi chưa đóng sẽ tiếp tục ở dấu nhắc `...`. Nhấn Ctrl-C
để xóa dữ liệu đang nhập, `.reset` để xóa các định nghĩa trong phiên, và Ctrl-D
hoặc `.exit` để đóng phiên. Các câu lệnh `import` và tài nguyên được phân giải
từ thư mục hiện tại đối với stdin và REPL, và từ thư mục chứa kịch bản đối với
`ebi run FILE`. Cả hai lệnh con đều hoạt động dưới `shrimply ebi`.

## Các lệnh con

* `lint`: phân tích cú pháp và kiểm tra kiểu cho tệp nguồn vào cùng các tệp được
  `import`, báo cáo cảnh báo hiệu năng tĩnh mà không tải tài nguyên dữ liệu hay
  dựng khung hình.
* `check`: đánh giá đầy đủ các giá trị, xác thực các ràng buộc trực quan và buộc
  chạy kiểm tra hình học gốc.
* `fmt FILE`: in mã nguồn đã được định dạng chuẩn mà không thực thi nó. Dùng
  `--check` để thoát với mã 1 nếu cần định dạng lại, `--write` để cập nhật trực
  tiếp tại chỗ một cách nguyên tử, hoặc `-` cho stdin. Các cờ bố cục:
  `--indent-width 2`, `--line-width 80`, `--tabs`. Kết hợp
  `lint`/`check --check-format` với `--deny-warnings` để bắt buộc chuẩn định
  dạng (mã `F101`).
* `duration`: tính toán chính xác thời lượng dòng thời gian mà không cần kết
  xuất. Báo cáo `forever` (kèm phần tiền tố hữu hạn) đối với các hoạt ảnh vô hạn
  tường minh.
* `inspect`: xuất các tệp nguồn phụ thuộc, đầu vào phản chiếu, kiểu và ký hiệu
  đã phân giải, bố cục thời gian, bằng chứng xác minh và chẩn đoán dưới dạng
  JSON.
* `render` / `pages` / `video` / `watch`: kết xuất một khung hình đơn lẻ (`--time`, `--frame`, hoặc `--page` tính từ 1), kết xuất mọi trang trình bày vào thư mục đầu ra (`pages --output DIR`), xuất video H.264 MP4, hoặc theo dõi thay đổi hệ thống tệp và tự động kết xuất lại. Xuất video yêu cầu `--duration` hữu hạn cho các cảnh không xác định thời lượng.
* `profile`: đo thời gian giai đoạn chuẩn bị và các lượt khung hình lạnh/ấm mà
  không raster hóa hay mã hóa PNG.

Bản cài đặt trên máy tính gửi trực tiếp khung hình GPU tới bộ mã hóa H.264 của
nền tảng thông qua `ebi video` hoặc `shrimply ebi video`. Tệp thực thi độc lập
được biên dịch riêng chấp nhận `--ffmpeg PATH` và truyền luồng RGBA tới tệp thực
thi FFmpeg được chỉ định.

## Ghi đè đầu vào phản chiếu

Truyền giá trị JSON có kiểu vào các đầu vào `reflect(...)` bằng `--set`. Lưu ví
dụ này thành `scene.ebi`.

```ebi
let seconds = reflect(2)
wait(seconds * 1s)
```

```console
$ shrimply ebi check scene.ebi --set scene.ebi::seconds=4
```

## Giá trị mặc định, cờ và mã thoát

* Mặc định: `1920×1080`, `30` FPS và `96` DPI (ghi đè bằng `--width`,
  `--height`, `--fps`, `--dpi`).
* `--progress` xuất tiến độ JSON theo từng giai đoạn ra stderr mà không làm thay
  đổi stdout.
* `--warn-operations N` và `--warn-prepare-ms N` điều chỉnh ngưỡng cảnh báo
  (không phải giới hạn thực thi).
* Mã thoát: `0` khi thành công, `1` khi có lỗi xác thực/đánh giá hoặc cảnh báo
  bị từ chối bởi `--deny-warnings`, `2` khi đối số không hợp lệ.
