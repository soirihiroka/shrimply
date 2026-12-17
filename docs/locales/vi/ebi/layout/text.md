# Văn bản

`Text` hiển thị kiểu chữ nhiều dòng có định dạng, tham gia vào [bố cục Box](../layout.md) và hỗ trợ chỉnh sửa nội dung có hoạt ảnh, đổi phông chữ cũng như con trỏ hiển thị.

```ebi-demo-open
let sample = """
First   line.
Second line with several words.
AnExtraordinarilyLongWord
""".trim()

mut mode: "normal" | "pre-wrap" | "nowrap" | "pre-line" = "normal"
mut breaking: "normal" | "anywhere" = "normal"
mut panel_width = 300pt
let heading = <Text font_size={20pt} fill="blue2" position={[0pt,-90pt]}>{mode} · {breaking}</Text>
let panel = <Box width={panel_width} height={145pt} p-16 rounded-lg bg-card_bg_dark
    white_space={mode} overflow_wrap={breaking} overflow-x-hidden
    x_align={Align.Center} y_align={Align.Center}>
    <Text font_size={18pt} text={sample} />
</Box>
panel
heading

let resize = <Animation flow="sequence">
    {animate(panel_width, to=185pt, duration=1.4s, ease="smootherstep")}
    {animate(panel_width, to=300pt, duration=1.4s, ease="smootherstep")}
</Animation>

<Animation>
    {resize.repeat(3)}
    <Animation flow="sequence">
        {wait(800ms)}
        {animate(mode, to="pre-wrap", duration=0s)}
        {wait(1.6s)}
        {animate(breaking, to="anywhere", duration=0s)}
        {wait(1.2s)}
        {animate(mode, to="nowrap", duration=0s)}
        {wait(1.3s)}
        {animate(mode, to="pre-line", duration=0s)}
        {wait(1.5s)}
        {animate(mode, to="normal", duration=0s)}
        {animate(breaking, to="normal", duration=0s)}
    </Animation>
</Animation>
```


## Ngắt dòng và khoảng trắng

`Text` mặc định dùng `whitespace-normal` (trong khi [Mã nguồn](../code.md) mặc định dùng `whitespace-pre`). Áp dụng tiện ích trực tiếp lên `Text`, kế thừa từ `Box` bao ngoài hoặc ràng buộc `white_space={mode}` để chuyển đổi linh hoạt:

| Tiện ích | Khoảng trắng và tab | Ngắt dòng tường minh | Tự xuống dòng ở mép hộp |
| --- | --- | --- | --- |
| `whitespace-normal` | Gộp gọn | Gộp gọn | Có |
| `whitespace-pre-wrap` | Giữ nguyên | Giữ nguyên | Có |
| `whitespace-pre-line` | Gộp gọn | Giữ nguyên | Có |
| `whitespace-nowrap` | Gộp gọn | Gộp gọn | Không |
| `whitespace-pre` | Giữ nguyên | Giữ nguyên | Không |

Thêm `wrap-anywhere` hoặc `wrap-break-word` (`overflow_wrap`) để ngắt các chuỗi dài vượt quá chiều rộng cố định, và `overflow-x-hidden` để cắt phần tràn theo chiều ngang.

## Phông chữ và độ đậm

- `Font(["Bricolage Grotesque", "sans-serif"])` chỉ định danh sách dự phòng theo thứ tự gồm các phông đã cài đặt, phông đi kèm, Google Fonts từ xa hoặc đường dẫn tương đối tới tệp phông chữ. `Text` mặc định dùng `Font(["sans-serif"])`; [Mã nguồn](../code.md) mặc định dùng `Font(["monospace"])`.
- Đặt `font_size={24pt}` (hoặc `text-sm`, `text-base`, `text-lg`, `text-xl`, `title`) và `font_weight={650}` (từ `1` đến `1000`, mặc định `400`; phông chữ biến thiên nội suy mượt mà các độ đậm trung gian).
- Đặt `fill="light1"`, `text-blue2` hoặc [chuyển sắc tuyến tính](../graphics.md#linear-gradients).

## Chỉnh sửa văn bản và con trỏ

Dùng `.edit(...)` để thay thế chuỗi hoặc `Font` của phần tử `Text` trên dòng thời gian, và gắn các giá trị `TextCursor` để hiển thị một hoặc nhiều con trỏ `(row, column)` đánh số từ 1:

```ebi-demo-open
let line = <Text font_size={28pt} font_weight={650} fill="light1"
    x_align={Align.Center} y_align={Align.Center}>Draft cut</Text>
line
wait(450ms)
line.edit("Draft timeline", animation="type", duration=650ms)
wait(450ms)
line.edit("Final timeline", animation="morph", duration=650ms)
wait(500ms)
```

```ebi-signature
text.edit(
    text?: String,
    font?: Font,
    animation: "morph" | "type" = "morph",
    duration: Duration = 0s,
    ease: Easing = "spring"
): Animation

TextCursor(
    row: Number,
    column: Number,
    shape: "bar" | "block" = "bar",
    color?: Color,
    width?: Length,
    radius?: Length
): TextCursor
```

- `"type"` giữ lại phần tiền tố chung, xóa lùi về vị trí khác biệt đầu tiên rồi gõ các ký tự mới.
- `"morph"` di chuyển các ký tự được giữ lại sang vị trí mới trong khi làm mờ dần các ký tự bị xóa và hiện dần các ký tự được thêm.
- Gọi `line.edit(font=new_font)` không kèm `text` để đổi phông chữ tại chỗ (hoặc ràng buộc `font={sig_font}` khi bản thân văn bản được điều khiển bằng tín hiệu).
- Truyền `cursors=[TextCursor(1, 1, shape="block", color=Color("#62a0ea66"))]` lên `Text` hoặc [Mã nguồn](../code.md) (`"bar"` đánh dấu điểm chèn; `"block"` phủ kín ô ký tự).
