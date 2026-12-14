# Mã nguồn

```ebi-demo-open
type PreviewEdit = "type" | "morph"
let effect: PreviewEdit = "type"
let pattern = r"0[0-9]"
let replacement = "04"
mut row = 1
mut column = 1
mut cursor_shape: "block" | "bar" = "block"
sig cursors: List<TextCursor> = [TextCursor(row, column, shape=cursor_shape)]
fn highlight(radius: Length): CodeTheme {
    return CodeTheme(selection=Color("#3584e470"), inactive_opacity=0.65, selection_radius=radius)
}

let view = <Code lang="python" width={84%} h-134 font_size={13pt} line_height={18pt}
    theme={highlight(0pt)} cursors={cursors} line_numbers={true} scope_indicators={true}
    position={[0pt, -14pt]} x_align={Align.Center} y_align={Align.Center}>
    def summarize(items):
        total = sum(items)
        return f"{total:02}"

    def report(items):
        label = summarize(items)
        return f"Total: {label}"
</Code>
let command_hint = <Text font={Font(["monospace"])} font_size={14pt} fill="blue2"
    position={[0pt, 81pt]} x_align={Align.Center} y_align={Align.Center}>NORMAL</Text>
view
command_hint
wait(450ms)
command_hint.edit("3Gf0v")
row = 3
column = 21
view.range(regex="0", within=view.range(name="summarize")).select(duration=250ms, ease="smooth")
wait(350ms)
command_hint.edit("l")
column = 22
view.range(regex=pattern).select(duration=250ms, ease="smooth")
view.style(theme=highlight(2pt), duration=500ms, ease="smooth")
wait(400ms)
command_hint.edit("<Esc>")
view.select(duration=200ms)
command_hint.edit(":%s/" + pattern + "/" + replacement + "/")
view.range(regex=pattern).select(duration=250ms, ease="smooth")
wait(650ms)
cursor_shape = "bar"
view.range(regex=pattern).edit(code=replacement, duration=750ms, animation=effect)
wait(400ms)
cursor_shape = "block"
command_hint.edit("ggzc")
row = 1
column = 1
view.range(name="summarize").fold(duration=150ms, ease="smooth")
wait(650ms)
command_hint.edit("zo")
view.range(name="summarize").unfold(duration=150ms, ease="smooth")
wait(900ms)
```

Bản xem trước mô phỏng một chuỗi thao tác chỉnh sửa trong Vim. `v` bắt đầu vùng
chọn theo ký tự, `l` mở rộng vùng chọn, `:%s` thay thế đoạn khớp biểu thức chính
quy, còn `zc` và `zo` đóng và mở khối thu gọn `summarize`. Hãy thử thay đổi
`replacement` hoặc đặt `effect = "morph"` trong mã nguồn.

Khi dùng mã nguồn nội tuyến, hãy chỉ định `lang` và truyền mã qua `code={source}`
hoặc đặt trực tiếp trong phần thân thẻ XML. Dùng `src="file.py"` để tải tệp theo
đường dẫn tương đối với mã nguồn cảnh. Đặt kích thước cố định cho phép bạn
[cuộn](elements/box.md#scrolling) hoặc [ngắt dòng dài](elements/text.md).

Phần tử `Code` mặc định dùng phông chữ đơn cách (monospace). `Text` mặc định
dùng phông chữ không chân (sans-serif).

Cả hai đều nhận một danh sách con trỏ. Dòng và cột bắt đầu từ 1. Con trỏ `"bar"`
đánh dấu vị trí chèn. Con trỏ `"block"` mặc định phủ lên ký tự kế tiếp. Đặt
`color`, `width` hoặc `radius` để tùy chỉnh cả hai hình dạng.

```ebi
<Text cursors={[
    TextCursor(1, 1, shape="block", color=Color("#62a0ea66")),
    TextCursor(1, 6, width=2pt, radius=1pt),
]}>Ready</Text>
```

## Áp bản vá và chỉnh sửa

`CodeStyle`, `CodeTheme` và `CodeSpan` là tên các kiểu bản ghi được trả về từ
các hàm khởi tạo cùng tên. `Text.edit` và `Code.edit` mặc định có thời lượng
`0s`. Thu gọn và mở rộng mặc định là `100ms`. Các phương thức có thời lượng khác
mặc định là `300ms`. Đặt `ease` để thay đổi nhịp độ của phép chỉnh sửa có thời
lượng; giá trị mặc định là `"spring"`.

```ebi-signature
view.edit(text?: String, font?: Font, animation: EditAnimation = "morph"): Animation
code.patch(patch?: String, src?: String, animation: EditAnimation = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: EditAnimation = "morph",
               file?: String): Animation
```

Dùng `edit(text, font=...)` trên `Text` hoặc `Code` để thay thế nội dung trên
dòng thời gian. Dùng `edit(font=...)` để đổi phông chữ mà vẫn giữ nguyên văn bản
hiện tại. Với văn bản điều khiển bởi tín hiệu, hãy gắn phông chữ vào một tín
hiệu để thay đổi nó theo thời gian. `Code` tự động tô sáng cú pháp cho đoạn thay
thế theo ngôn ngữ hiện hành. Dùng `selection.edit(code=...)` để thay thế một
phạm vi mã nguồn, hoặc truyền chuỗi unified diff vào `code.patch(patch=...)`. Cả
hai phương thức đều nhận tệp thay thế hoặc tệp bản vá qua `src=...` thay cho nội
dung nội tuyến. Chỉ định `file` khi bản diff chứa thay đổi cho nhiều tệp.

* `type` giữ lại tiền tố chung của đoạn thay đổi, xóa lùi đến vị trí khác biệt đầu tiên rồi gõ nội dung thay thế.
* `morph` di chuyển phần văn bản được giữ lại và làm mờ dần các ký tự thêm vào hoặc biến mất.

`EditAnimation` là `"type" | "morph"`. Các phương thức có thời lượng nhận một `Easing` như `"linear"` hoặc `"smooth"`.

## Chọn phạm vi

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` cần một bộ chọn và phải khớp duy nhất một vị trí. `ranges` trả về tất cả
các đoạn khớp (có thể rỗng); `occurrence` chỉ khả dụng trên `range`.

| Bộ chọn | Ý nghĩa |
| --- | --- |
| `name="WorkQueue.push"` | Tên khai báo đầy đủ; tên đơn duy nhất cũng hoạt động. |
| `level=2` | Độ sâu cú pháp. |
| `line=24, end_line=28` | Khoảng dòng mã nguồn. |
| `line=24, column=8, length=5` | Văn bản nằm trong một dòng mã nguồn. |
| `character=120, length=8` | Văn bản tại vị trí ký tự toàn cục. |
| `regex="return [0-9]+", occurrence=2` | Đoạn khớp biểu thức chính quy; dùng chuỗi thô (raw string) cho dấu ngoặc nhọn trong regex. |
| `within=code.range(name="WorkQueue")` | Giới hạn một bộ chọn khác bên trong khoảng này. |

Dòng, cột, ký tự và số lần xuất hiện (`occurrence`) đều bắt đầu từ 1. Bộ chọn
`end_line` bao gồm cả dòng đó; điểm kết thúc của `CodeRange` trả về không bao
gồm vị trí cuối (exclusive). Các phạm vi đã gắn thuộc về một khung hiển
thị/phiên bản nhất định. Hãy truy vấn lại sau khi áp bản vá; các chuỗi gọi nội
tuyến được phân giải tại thời điểm đặt hoạt ảnh.

## Thu gọn và định kiểu

```ebi-demo-open
let alternate: "fade" | "morph" = "fade"
let view = <Code lang="python" width={86%} h-114 font_size={12pt}
    line_numbers={true} scope_indicators={true}
    x_align={Align.Center} y_align={Align.Center}>
    def total(x, y):
        result = x + y
        return result

    print(total(2, 3))
</Code>
let scope = view.range(name="total")
view
wait(500ms)
scope.fold(duration=300ms, ease="linear")
wait(400ms)
scope.unfold(duration=300ms, ease="linear")
wait(500ms)
scope.fold(animation=alternate, duration=300ms, ease="linear")
wait(400ms)
scope.unfold(animation=alternate, duration=300ms, ease="linear")
wait(500ms)
```

Lần thu gọn và mở rộng đầu tiên sử dụng `"collapse"` và `"expand"` theo mặc
định. Chiều cao hiển thị của thân khối thay đổi khi các dòng bên dưới dịch
chuyển. Cặp thứ hai dùng `"fade"` để chuyển mờ chéo giữa hai bố cục. Hãy thử đặt
`alternate = "morph"` để di chuyển phần văn bản giữ lại và làm mờ các đoạn thay
đổi.

```ebi-signature
selection.fold(animation: "collapse" | "morph" | "fade" = "collapse"): Animation
selection.unfold(animation: "expand" | "morph" | "fade" = "expand"): Animation
selection.select(): Animation
selection.scroll_to(align: "nearest" | "start" | "center" | "end" = "nearest"): Animation
selection.style(style: CodeStyle): Animation
code.select(ranges?: List<CodeRange>): Animation
code.style(spans?: List<CodeSpan>, theme?: CodeTheme,
           line_numbers?: Bool, scope_indicators?: Bool): Animation
```

Thao tác thu gọn tác động độc lập lên từng phạm vi. Một vùng chọn theo dòng hoặc
biểu thức chính quy sẽ chọn phạm vi bao chứa trong cùng của nó. Các tùy chọn
hoạt ảnh tương tự cũng hoạt động với `code.fold(range=selection)` và
`code.unfold(range=selection)`.

`CodeStyle` nhận các thuộc tính fill, background, opacity, bold, italic,
underline và strike; `CodeTheme` áp dụng các quy tắc tô sáng theo tên nhóm bắt
(capture), còn `CodeSpan` ghi đè trực tiếp các phạm vi mã nguồn cụ thể. Span
khai báo sau sẽ thắng. `code.select()` xóa vùng chọn; `code.style(spans=[])` xóa
các ghi đè span.

Đặt `selection` trên `CodeTheme` để điều khiển màu và độ mờ alpha của vùng tô
sáng, và `selection_radius` để điều khiển bán kính bo góc của nó. Dùng
`code.style(theme=..., duration=...)` để tạo hoạt ảnh cho cả hai thay đổi trong
khi một phạm vi đang được chọn. Đặt `inactive_opacity=1` để giữ nguyên độ mờ đục
tối đa cho phần mã xung quanh.

Số dòng và chỉ báo phạm vi mặc định được ẩn. Tạo hoạt ảnh hiển thị chúng bằng
`code.style(line_numbers=true, scope_indicators=true)`. Biểu tượng mũi tên chỉ
phạm vi sẽ xoay theo trạng thái thu gọn. Thuộc tính do tín hiệu điều khiển phải
được thay đổi thông qua đầu vào của nó, thay vì dùng một thao tác style/patch
thứ hai.

Các ngôn ngữ được tích hợp sẵn: Ebi, Python, Rust, JavaScript, TypeScript, TSX,
C/C++, JSON, Bash, TOML, YAML, SQL và văn bản thuần. Mã hiển thị có lỗi cú pháp
vẫn hiển thị bình thường kèm theo chẩn đoán cú pháp.
