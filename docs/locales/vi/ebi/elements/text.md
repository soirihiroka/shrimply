# Văn bản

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

Khung hiển thị liên tục thu hẹp và mở rộng khi quy tắc xuống dòng thay đổi. Hãy quan sát các khoảng trắng sau *First*, dấu ngắt dòng trước *Second*, và vị trí từ dài bị ngắt.

Dấu ngoặc kép ba giữ nguyên dấu ngắt dòng và khoảng trắng. Gọi `.trim()` để xóa khoảng trắng ở cả hai đầu chuỗi. Dùng `r"""` khi bạn muốn giữ nguyên dấu ngoặc nhọn dưới dạng văn bản thuần.

## Chọn quy tắc xuống dòng

`Text` bắt đầu với `whitespace-normal`. Áp dụng lớp tiện ích cho văn bản hoặc `Box` cha của nó, hoặc ràng buộc `white_space={mode}` để thay đổi quy tắc trong khi chạy hoạt ảnh.

| Tiện ích | Khoảng trắng và tab | Ngắt dòng tường minh | Tự xuống dòng ở mép hộp |
| --- | --- | --- | --- |
| `whitespace-normal` | Gộp gọn | Gộp gọn | Có |
| `whitespace-pre-wrap` | Giữ nguyên | Giữ nguyên | Có |
| `whitespace-pre-line` | Gộp gọn | Giữ nguyên | Có |
| `whitespace-nowrap` | Gộp gọn | Gộp gọn | Không |
| `whitespace-pre` | Giữ nguyên | Giữ nguyên | Không |

Dùng `wrap-anywhere` hoặc `wrap-break-word` để ngắt một từ dài có nguy cơ tràn khỏi chiều rộng cố định. Để cắt phần bị tràn, dùng `overflow-x-hidden`. [Mã nguồn](../code.md) mặc định dùng `whitespace-pre` và giữ nguyên số dòng nguồn khi một dòng tự xuống dòng.

## Chọn phông chữ

Đặt `font_size={24pt}` và `font={Font(["sans-serif"])}` để chọn họ phông chữ và cỡ chữ.

Đặt `font_weight={650}` để chữ đậm hơn. Độ đậm nằm trong khoảng từ 1 đến 1000 và mặc định là 400. Phông chữ biến thiên (variable font) có thể dùng các mức độ đậm nằm giữa các kiểu được đặt tên.
