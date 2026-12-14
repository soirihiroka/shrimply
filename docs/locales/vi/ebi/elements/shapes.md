# Hình khối và Biểu tượng

Dùng `Path` để vẽ đường thẳng, cung tròn, hình tròn và các hình khép kín. Mỗi phân đoạn bắt đầu từ điểm cuối của phân đoạn liền trước. Đường thẳng chỉ định điểm đích bằng `to`. Cung tròn chỉ định tâm bằng `center` và góc quét bằng `sweep`. Khoảng cách từ điểm hiện tại đến tâm quyết định bán kính. Góc dương quét theo chiều kim đồng hồ, góc âm quét ngược chiều kim đồng hồ, và 360 độ tạo thành một hình tròn khép kín.

```ebi-demo-open
Path(start = [-52pt, -24pt], segments = [
    {to = [0pt, -24pt]},
    {center = [0pt, 0pt], sweep = 90deg},
    {to = [24pt, 32pt]},
], width = 6pt, cap = "round", fill = Color("blue2"))

Path(position = [95pt, 0pt], start = [24pt, 0pt],
    segments = [{center = [0pt, 0pt], sweep = 360deg}],
    closed = true, fill = Color("purple3"))
```

Một đường dẫn mở mặc định dùng nét vẽ dày 1pt. Đặt `width` để thay đổi độ dày. Một đường dẫn kín nối điểm đầu với điểm cuối và tô kín vùng bao quanh trừ khi bạn đặt độ dày nét vẽ. `cap` chấp nhận `"butt"` (mặc định), `"round"`, hoặc `"square"`. `join` chấp nhận `"round"` (mặc định), `"bevel"`, hoặc `"miter"`.

Dùng [màu sắc và dải màu chuyển sắc](../types/colors.md) cho màu tô và [các phương thức hoạt ảnh](../animation.md#animation-methods) để di chuyển hoặc làm hiện dần đường dẫn. Dùng `Box` cho các phần tử hình chữ nhật cần thêm bố cục hoặc góc bo tròn.

## Biểu tượng

Dùng `Icon` để vẽ từ một bộ biểu tượng tích hợp sẵn. Dùng `fill` hoặc các lớp tiện ích chuyển sắc để tô màu hình vẽ, bao gồm cả nét viền của nó. Biểu tượng là các đường dẫn vector và co giãn sắc nét theo cảnh.

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Bộ biểu tượng | `variant` |
| --- | --- | --- |
| `adw` (mặc định) | Adwaita và GNOME Icon Development Kit | `symbolic` |
| `fluent` | Microsoft Fluent UI System Icons | `regular` (mặc định), `filled`, `light` |
| `material` | Google Material Symbols | `outlined` (mặc định), `rounded`, `sharp`, `outlined-filled`, `rounded-filled`, `sharp-filled` |

Tên biểu tượng Adwaita chấp nhận hậu tố tùy chọn `-symbolic`. Fluent và Material sử dụng các tên như `mail`, `arrow_left` và `calendar_month`. Khả năng hỗ trợ tùy thuộc vào từng biểu tượng và biến thể. API hỗ trợ đồ họa dựa trên đường dẫn và sẽ báo lỗi đối với những biểu tượng yêu cầu ảnh nhúng hoặc hiệu ứng SVG.

Mặc định biểu tượng giữ kích thước gốc. Đặt `width` hoặc `height` để thay đổi kích thước theo đúng tỷ lệ. Nếu đặt cả hai, hình vẽ sẽ được căn giữa trong khung và giữ nguyên tỷ lệ khung hình. Biểu tượng chấp nhận các thuộc tính bố cục và hoạt ảnh thông thường của phần tử, bao gồm độ mờ đục, góc xoay và tỷ lệ phóng đại. Bạn cũng có thể gọi `Icon("search", set = "material", width = 24pt, fill = Color("blue2"))`.
