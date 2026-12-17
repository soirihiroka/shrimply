# Hình khối và Biểu tượng

## Đường dẫn vector

Dùng `Path` để vẽ đường gấp khúc, cung tròn và các hình vector khép kín. Mỗi đoạn bắt đầu tại điểm kết thúc của đoạn trước: `{to = [x, y]}` vẽ một đoạn thẳng, còn `{center = [cx, cy], sweep = angle}` quét một cung tròn quanh `center` (góc dương quét theo chiều kim đồng hồ; `360deg` vẽ một hình tròn đầy đủ).

```ebi-demo-open
mut head = 0.25

Path(start=[-110pt, -24pt], segments=[
    {to=[-58pt, -24pt]},
    {center=[-58pt, 0pt], sweep=90deg},
    {to=[-34pt, 32pt]},
], width=6pt, cap="round", fill=Color("blue2"))

Path(position=[18pt, 0pt], start=[26pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, fill=Color("purple3"))

Path(position=[102pt, 0pt], start=[28pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, width=5pt, cap="round", progress=head, span=0.35, fill=Color("orange3"))

animate(head, to=1, duration=1.8s, ease="linear")
```

- Đường dẫn mở mặc định dùng nét vẽ `1pt` (`width=1pt`). Đường dẫn khép kín (`closed=true`) nối điểm cuối trở lại `start` và tô màu phần bên trong trừ khi bạn đặt độ rộng nét `width` tường minh.
- `cap` chấp nhận `"butt"` (mặc định), `"round"` hoặc `"square"`; `join` chấp nhận `"round"` (mặc định), `"bevel"` hoặc `"miter"`.
- Trên bất kỳ `Path` có nét vẽ nào, `progress` (`0..1`, mặc định `1`) định vị đầu mút dẫn đầu theo tỷ lệ chiều dài đường dẫn và `span` (`0..1`, mặc định `1`) giới hạn phần vệt hiển thị phía sau nó.
- Tạo kiểu đường dẫn bằng [màu sắc hoặc chuyển sắc tuyến tính](../graphics.md) và tạo hoạt ảnh bằng các [phương thức hoạt ảnh](../animation.md#animation-methods) như `create()`, `write()` và `transform_to(...)`. Để uốn biến dạng lưới tọa độ và đường gấp khúc bằng một hàm ánh xạ 2D, xem [Lưới và đường dẫn có thể biến dạng](../charts/functions-and-data.md#deformable-grids-and-paths).

## Vệt chuyển động

`TracedPath(marker, window=850ms)` vẽ một vệt có thể tua thời gian bám theo khoảng `window` gần nhất của `marker.position` (mặc định `1s`). Gắn `marker` sau vệt để vẽ nó nằm phía trên:

```ebi-scene
../scenes/traced_path.ebi
```

- Căn giữa điểm đánh dấu (`x_align={Align.Center}`, `y_align={Align.Center}`), dùng tọa độ theo điểm (point) cho `position`, và đặt cả hai phần tử ở cấp cao nhất hoặc trong cùng một `Box` có kích thước cố định với `absolute` trên điểm đánh dấu (giữ cả hai nằm ngoài các danh sách `sig` động).
- Tăng `samples` (mặc định `64`) cho các khúc cua gắt hơn và tạo kiểu nét vẽ bằng `width`, `fill`, `opacity`, `cap` và `join`.

## Biểu tượng

Dùng `Icon` để kết xuất đồ họa vector có thể co giãn từ các danh mục biểu tượng tích hợp sẵn của Ebi, tô màu bằng `fill` hoặc các [tiện ích chuyển sắc](../graphics.md#linear-gradients):

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Danh mục | `variant` |
| --- | --- | --- |
| `"adw"` (mặc định) | Adwaita và GNOME Icon Development Kit | `"symbolic"` (hậu tố `-symbolic` tùy chọn trong `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (mặc định), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (mặc định), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Đặt một chiều (`width` hoặc `height`) để co giãn theo tỷ lệ, hoặc đặt cả hai để căn giữa biểu tượng bên trong khung đó trong khi vẫn giữ nguyên tỷ lệ khung hình. Bạn cũng có thể gọi `Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
