# Manim

Shrimply có thể đưa một cảnh [3b1b Manim](https://github.com/3b1b/manim) lên dòng
thời gian. Cảnh được kết xuất ở đúng kích thước khung hình và tốc độ khung hình
của dự án, với nền trong suốt.

Tệp Manim cần được phê duyệt trước khi chạy. Xem [Tin cậy nguồn](../integrations.md#source-trust).

Các cảnh Manim chỉ hoạt động trong dự án cục bộ trên máy tính và không tương thích với dự án chia sẻ trên [Project Server](../../servers/project-server.md) hoặc [trình chỉnh sửa web](../web.md). Vì Manim thực thi Python trực tiếp với các tệp cục bộ và có thể nhập các mô-đun cùng cấp hoặc tài nguyên bên ngoài, hãy kết xuất cảnh Manim thành tệp phương tiện trước khi thêm vào dự án chia sẻ.

## Tạo một cảnh

Shrimply sử dụng một phiên bản ManimGL được ghim cố định. Trên Windows và Flatpak,
lần đầu tiên bạn mở một cảnh Manim, Shrimply sẽ tải môi trường Manim và lưu đệm
để sử dụng ngoại tuyến. Windows dùng `uv` từ biến môi trường `UV` hoặc trên `PATH`
khi có sẵn. Nếu không, Shrimply sẽ tải và xác minh `uv.exe` rồi lưu tại
`%LOCALAPPDATA%\Shrimply\uv`.

Tệp cảnh nhập `manimlib` và định nghĩa ít nhất một lớp con của `Scene`.

```python
from manimlib import *


class HelloShrimply(Scene):
    def construct(self):
        square = Square()
        circle = Circle()
        circle.set_fill(BLUE, opacity=0.5)

        self.play(ShowCreation(square))
        self.wait()
        self.play(ReplacementTransform(square, circle))
        self.wait()
```

Các lệnh `play` và `wait` của cảnh quyết định thời lượng của nó. Shrimply cập
nhật mục trên dòng thời gian theo thời lượng đó sau khi cảnh tải xong. Cảnh không
có lệnh `play` hoặc `wait` sẽ trở thành một khung hình tĩnh duy nhất.

## Nhập và chỉnh sửa cảnh

Nhập tệp `.py` vào rãnh video bằng **Nhập phương tiện…**, hoặc kéo thả tệp vào
dòng thời gian. Chọn mục đó để mở các điều khiển Manim trong bảng thuộc tính.

Nếu tệp định nghĩa nhiều lớp cảnh, hãy chọn một lớp bằng mục **Cảnh**. Đổi cảnh
sẽ xóa các giá trị tham số của cảnh đã chọn trước đó. **Khử răng cưa** làm mượt
cạnh hình nhưng mất nhiều thời gian hơn.

Sau khi chỉnh sửa mã nguồn Python, nhấp nút tải lại trong bảng thuộc tính Manim
để dựng lại cảnh và làm mới danh sách cảnh cùng tham số. Lỗi Python cũng hiển
thị ngay trong bảng thuộc tính đó.

## Hiển thị tham số trong bảng thuộc tính

`shrimply_manim` biến các giá trị Python thành điều khiển trong bảng thuộc tính.
Mỗi lời gọi trả về giá trị đã thiết lập trong Shrimply, hoặc giá trị mặc định
nếu chưa thiết lập. Shrimply cung cấp `shrimply_manim` khi tải cảnh. Mô-đun này
không thuộc Manim gốc.

Gọi các hàm bên trong `construct` để mỗi cảnh chỉ hiển thị các điều khiển của
riêng nó:

```python
from fractions import Fraction

from manimlib import *
from shrimply_manim import use_color, use_fraction, use_float, use_option


class ReflectedScene(Scene):
    def construct(self):
        radius = use_float(
            1.0,
            min=0.25,
            max=3.0,
            step=0.25,
            key="radius",
            label="Radius",
        )
        color = use_color("blue3", key="color", label="Color")
        entrance = use_option(
            ["Draw", "Fade"],
            key="entrance",
            label="Entrance",
        )
        hold = use_fraction(
            Fraction(1, 2),
            key="hold",
            label="Hold time",
        )

        circle = Circle(radius=radius)
        circle.set_fill(color, opacity=0.5)
        if entrance == "Draw":
            self.play(ShowCreation(circle))
        else:
            self.play(FadeIn(circle))
        self.wait(hold)
```

### Các điều khiển khả dụng

| Hàm | Điều khiển bảng thuộc tính | Tùy chọn hữu ích |
| --- | --- | --- |
| `use_int(default=0)` | Trường số nguyên | `min`, `max` và `step` dương |
| `use_float(default=0.0)` | Trường số thập phân | `min`, `max` và `step` dương |
| `use_fraction(default=Fraction(0))` | Trường số thập phân chính xác | Dùng cho thời lượng và các giá trị khác cần giữ độ chính xác tuyệt đối |
| `use_color(default="blue3")` | Bộ chọn màu | Giá trị `#RRGGBB` hoặc màu Adwaita từ `blue1` đến `blue5`, và tương tự cho green, yellow, orange, red, purple, brown, light và dark |
| `use_option(options, default=None)` | Menu lựa chọn | Một dãy không rỗng gồm các chuỗi duy nhất; phần tử đầu tiên là mặc định khi bỏ qua `default` |
| `use_bool(default=False)` | Công tắc | `True` hoặc `False` |
| `use_string(default="")` | Trường văn bản một dòng | Bất kỳ chuỗi nào |

Mọi hàm cũng chấp nhận các đối số chỉ dùng theo từ khóa là `key` và `label`.
`label` là tên hiển thị trong bảng thuộc tính. `key` là định danh ổn định dùng
để lưu giá trị trong dự án.

### Quy tắc thiết kế tham số

* Đặt cho mỗi tham số một `key` rõ ràng và duy nhất. Khóa được tạo tự động sẽ
  phụ thuộc vào thứ tự gọi, nên việc thêm hoặc di chuyển tham số có thể gắn giá
  trị đã lưu vào nhầm điều khiển.
* Giữ các lời gọi không phụ thuộc điều kiện và theo thứ tự ổn định, để bảng thuộc
  tính không bị xáo trộn khi một tham số khác thay đổi.
* Xem kiểu dữ liệu của một khóa là cố định. Nếu kiểu thay đổi, hãy chọn một khóa
  mới hoặc đặt lại tham số trong bảng thuộc tính.
* Tham số đặt ở phạm vi mô-đun, kể cả trong mô-đun cùng cấp được cảnh nhập vào,
  sẽ xuất hiện trên mọi cảnh trong tệp. Các giá trị riêng của từng cảnh nên đặt
  trong `construct`.
