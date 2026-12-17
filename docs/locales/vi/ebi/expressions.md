# Biểu thức thuộc tính

Nhấn nút mã lệnh bên cạnh một thuộc tính trong trình kiểm tra để điều khiển nó
bằng [Ebi](syntax.md). Biểu thức nhận giá trị `value` thông thường hoặc theo
khung hình chính của thuộc tính và được đánh giá tại thời điểm hiện tại của
clip; biểu thức cuối cùng tạo ra giá trị mới.

```ebi
value + sin(t)
```

Để nhận gợi ý hoàn thành mã bằng AI trực tiếp khi chỉnh sửa biểu thức trên máy
tính, xem [Tích hợp GitHub Copilot](../editor/integrations/copilot.md).

## Viết biểu thức

Dùng `return` khi kịch bản có rẽ nhánh. Dấu ngoặc đơn quanh điều kiện là tùy
chọn:

```ebi
if t < 1s {
    return value
} else if t < 2s {
    return value * 2
}
value * 3
```

Dùng `condition ? yes : no` để chọn một giá trị; chỉ nhánh được chọn mới thực
thi:

```ebi
t < 1 ? 0 : 100
```

Biểu thức thuộc tính hỗ trợ toán học, danh sách, hàm có kiểu, biến cục bộ và [giá trị chia sẻ](variables.md#sharing-values-between-clips). Việc dựng cảnh, lập lịch hoạt ảnh, đọc tài nguyên và nhập mô-đun đòi hỏi một [cảnh Ebi](elements.md).

Ví dụ, hãy đặt biểu thức này vào **Position**. Trong **Signals**, đặt **Gain** thành khoảng cách mong muốn và chọn một giá trị xuất dạng số như `wave` cho **Level source**. Với các giá trị mặc định cục bộ, clip dịch chuyển 25 pixel sang phải. Các biểu thức và cảnh khác có thể dùng `offset` làm nguồn.

```ebi
sig level = reflect(0.25)
let gain = reflect(100)
export sig offset = level * gain
value + [offset, 0]
```

Để chia sẻ một thuộc tính số có keyframe mà không làm thay đổi nó, hãy đặt `export sig amount = value` ở dòng đầu tiên và `value` ở dòng cuối cùng.

## Giá trị thuộc tính

* Kiểu số cung cấp `value` và `x`.
* Vectơ 2D và 3D cung cấp `value` dưới dạng danh sách số có kích thước cố định,
  cùng các thành phần `x`, `y` và (với 3D) `z`. Hãy trả về một danh sách có
  cùng kích thước.
* Màu sắc cung cấp một `Color` cùng các kênh `r`, `g`, `b` và `a` trong khoảng
  `0..1`. Hãy trả về một màu Ebi như `Rgb(r, g, b, alpha=0.5)` hoặc
  `Hsv(120deg, 0.8, 1)`.
* Kiểu logic và văn bản trả về `Bool` và `String`. Với lựa chọn rời rạc, hãy
  trả về khóa tùy chọn tương ứng dưới dạng chuỗi.

Cộng trực tiếp một vectơ vào vị trí có hoạt ảnh:

```ebi
value + [0, sin(t * 4) * 20]
```

## Giá trị dự án và thời gian

* `t` là thời gian biểu thức của clip (`time` và `local_t` là các bí danh). Các
  giá trị này cùng `duration` sử dụng kiểu `Duration` chính xác của Ebi, và tự
  chuyển sang giây khi dùng như một `Number`.
* `fps` là tốc độ khung hình hiệu dụng dùng kiểu `Rate` chính xác; nhân một
  khoảng thời lượng với `fps` sẽ cho ra số khung hình.
* `canvas_width` và `canvas_height` trả về kích thước khung vẽ (canvas) của dự
  án. `media_width` và `media_height` (các bí danh `source_width` /
  `source_height`) trả về kích thước nguồn hoặc quay về kích thước khung vẽ nếu
  không có.
* `seed` là số nguyên tất định ứng với đối tượng và thời điểm hiện tại.

`frame_index(t, fps)` trả về chỉ số khung hình chứa thời điểm `t`.
`timecode(frame, fps, drop_frame=false)` định dạng một chỉ số khung hình không
âm thành mã thời gian SMPTE, còn `timecode_parts` trả về
`{hours, minutes, seconds, frames}`:

```ebi
timecode(frame_index(t, fps), fps, drop_frame=true)
```

## Toán học và âm thanh

`sin`, `cos` và `tan` nhận góc tính theo radian hoặc góc kèm đơn vị như
`45deg`. `lerp(a, b, progress)` nội suy giữa các số hoặc các danh sách số cùng
kích thước. `trunc` loại bỏ phần thập phân của một số.

`random()` trả về một mẫu ngẫu nhiên tất định trong khoảng `[-1, 1)`. `shake()`
tạo nhiễu mượt theo thời gian hiện tại — truyền vào một pha không thứ nguyên để
kiểm soát tốc độ và các hạt giống (seed) khác nhau cho những trục độc lập:

```ebi
let phase = t * 8
value + [shake(phase, 0), shake(phase, 1)] * 12
```

`vol()` trả về biên độ đỉnh hiện tại của toàn bộ bản phối âm thanh trong khoảng
`0..1`. `vol([0, 2])` chọn các rãnh âm thanh đánh số từ 0. `mouth()` và
`mouth([0, 2])` tuân theo cùng quy tắc chọn rãnh; xem
[Đồng bộ khẩu hình](lip-sync.md).

## Lỗi

Khi biểu thức trống, bị tắt, gặp lỗi hoặc trả về sai kiểu dữ liệu, Shrimply sẽ
quay về giá trị thông thường hoặc giá trị khung hình chính của thuộc tính.
