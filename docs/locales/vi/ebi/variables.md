# Biến

```ebi-demo-open
mut level = 0.25
let track_width = 252pt
sig bar_width = track_width * level
sig diameter = 32pt + 88pt * level
sig angle = 180deg * level

<Box flex-col items-center gap-12 x_align={Align.Center} y_align={Align.Center}>
    <Box width={track_width} h-120>
        <Box absolute width={diameter} height={diameter} rounded-full bg-green3
            position={[-25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
        <Box absolute w-84 h-54 rounded-6 bg-orange2 rotation={angle}
            position={[25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
    </Box>
    <Text font_size={36pt} font_weight={650} fill="light1">{level:.0%}</Text>
    <Box width={track_width} h-8 rounded-full bg-dark3>
        <Box absolute width={bar_width} h-full rounded-full bg-blue3
            x_align={Align.Start} y_align={Align.Center} />
    </Box>
</Box>

animate(level, to=0.9, duration=1.4s, ease="smootherstep")
animate(level, to=0.25, duration=1.4s, ease="smootherstep")
```


## Khai báo biến và tính phản ứng

Ebi có ba dạng khai báo biến:

- `let` chụp lại một bản sao bất biến của giá trị tại thời điểm hiện tại.
- `mut` tạo một biến đầu vào khả biến mà bạn có thể gán lại hoặc điều khiển bằng
  `animate(...)`.
- `sig` định nghĩa một tín hiệu phản ứng được suy xuất từ các đầu vào khác và tự
  động cập nhật mỗi khi các đầu vào đó thay đổi.

Các tên tiêu chuẩn được bảo vệ, và việc che khuất (shadowing) một biến đã khai
báo ở phạm vi bao ngoài sẽ gây lỗi.

Thuộc tính của phần tử giữ nguyên các biểu thức động (live). Hãy dùng
`let saved = level` khi bạn cần một ảnh chụp cố định thay vì phụ thuộc động. Các
biểu thức tín hiệu phải thuần túy, và hai hoạt ảnh không thể ghi đồng thời vào
cùng một đầu vào `mut`.

Để truyền và trả về tín hiệu động trong hàm, xem
[Tham số và giá trị trả về kiểu tín hiệu](functions.md#signal-parameters-and-returns).
Để tạo hoạt ảnh tín hiệu theo khung hình chính, xem [Đường cong](types/curves.md).

## Đầu vào phản chiếu

`reflect(default, key=..., label=...)` công khai một đầu vào có kiểu ở phạm vi
mô-đun để có thể điều chỉnh giá trị trong trình kiểm tra của Shrimply,
playground trên trình duyệt hoặc [CLI](cli.md#reflected-input-overrides):

```ebi-demo
let title = reflect("Opening titles")
let accent = reflect(Color("blue3"), key="palette.accent", label="Accent Color")
let max_lines: Option<Number> = reflect(None)
let opacity: Percent<0%, 100%, 5%> = reflect(50%)
let style = { fill=reflect(Color("light1")), radius=reflect(12pt) }
{title=title, colors=[accent, style.fill], max_lines=max_lines, opacity=opacity, style=style}
```


### Kiểu số và kiểu đơn vị có giới hạn

`Percent<0%, 100%, 5%>` khai báo giá trị tối thiểu (bao gồm), giá trị tối đa
(bao gồm) và bước nhảy của điều khiển trong trình kiểm tra theo đúng thứ tự đó.
Cả ba đối số đều sử dụng đơn vị của kiểu gốc — ví dụ `Number<0.25, 3, 0.05>` cho
tốc độ phát lại hoặc `Duration<0s, 2s, 50ms>` cho độ trễ. Một giá trị tường minh
như `53%` vẫn hợp lệ miễn là nằm trong giới hạn, và Ebi kiểm tra giới hạn đối
với cả giá trị mặc định lẫn giá trị ghi đè.

Bạn có thể đặt tên cho từng đối số để thiết lập độc lập. Ví dụ,
`Length<step=1pt>` giữ chiều dài không giới hạn và đặt bước tăng 1 pt cho điều
khiển trong trình kiểm tra. `Length<12pt, step=1pt>` đồng thời đặt mức tối
thiểu. Các giới hạn và bước tăng bị lược bỏ sẽ dùng cài đặt của kiểu gốc.

### Quy tắc phản chiếu

- Khóa mặc định có dạng `relative/file.ebi::variable_name` (cộng thêm đường dẫn
  trường lồng nhau như `style.fill`). Đặt tường minh `key="..."` để giữ các giá
  trị ghi đè đã lưu ổn định ngay cả khi đổi tên biến; khóa trùng lặp sẽ gây lỗi.
- `reflect` phải được thực thi đúng một lần ở phạm vi mô-đun, bên ngoài các hàm phụ trợ, vòng lặp và nhánh điều kiện. Trong khai báo `sig`, nó phải là toàn bộ biểu thức khởi tạo; hãy đặt các phép tính trong một tín hiệu riêng.

### Chia sẻ giá trị giữa các clip

Trong Shrimply, `let gain = reflect(100)` cung cấp cho clip một hằng số có thể chỉnh sửa. Hãy dùng `sig level = reflect(0.25)` khi đầu vào cũng cần chấp nhận kết nối từ nguồn khác. Giá trị mặc định cung cấp giá trị cục bộ cho đến khi bạn ghi đè hoặc kết nối một nguồn.

Thêm tiền tố `export` trước `let` hoặc `sig` ở cấp cao nhất để chia sẻ giá trị đó cho các clip khác. Ví dụ, cảnh này xuất ra một số thay đổi theo thời gian và một màu có thể chỉnh sửa.

```ebi
export let accent = reflect(Color("red"))
mut progress = 0
export sig wave = progress * 0.5
<Box w-100 h-100 fill={accent} opacity={wave}/>
animate(progress, to=1, duration=2s)
```

Trong bảng kiểm tra **Signals** của clip nhận, hãy chọn một giá trị xuất tương thích từ menu **source** của đầu vào. Menu liệt kê các cảnh và [biểu thức thuộc tính](expressions.md) trong cùng chuỗi và loại trừ các kết nối có thể tạo thành vòng lặp. Shrimply lấy mẫu nguồn tại thời điểm hiện tại của chuỗi theo đồng hồ riêng của clip nguồn. Chọn **Local** để ngắt kết nối và khôi phục giá trị cục bộ của bạn. Một giá trị xuất bị thiếu sẽ hiển thị là **Unavailable** cho đến khi bạn ngắt kết nối hoặc chọn nguồn thay thế.
