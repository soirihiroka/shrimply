# Hình khối và Biểu tượng

## Đường dẫn vector

Dùng `Path` để vẽ đường gấp khúc, cung tròn và các hình vector khép kín. Mỗi đoạn bắt đầu tại điểm kết thúc của đoạn trước: `{to = [x, y]}` vẽ một đoạn thẳng, còn `{center = [cx, cy], sweep = angle}` quét một cung tròn quanh `center` (góc dương quét theo chiều kim đồng hồ; `360deg` vẽ một hình tròn đầy đủ).

```ebi-demo-open
mut turn = 0.25

let ribbon = Path(
    position = [-145pt, 0pt],
    start = [-38pt, 34pt],
    segments = [
        { to = [-38pt, -12pt] },
        { center = [-19pt, -12pt], sweep = 180deg },
        { to = [0pt, 12pt] },
        { center = [19pt, 12pt], sweep = -180deg },
        { to = [38pt, -34pt] },
    ],
    width = 6pt,
    cap = "round",
    fill = LinearGradient(
        angle = 35deg,
        stops = [{ offset = 0, color = Color("blue2") }, { offset = 1, color = Color("green2") }]
    )
)

let arch = Path(
    position = [0pt, 0pt],
    start = [-32pt, 34pt],
    segments = [
        { to = [-32pt, -2pt] },
        { center = [0pt, -2pt], sweep = 180deg },
        { to = [32pt, 34pt] },
    ],
    closed = true,
    fill = LinearGradient(
        angle = 135deg,
        stops = [{ offset = 0, color = Color("purple2") }, { offset = 1, color = Color("purple4") }]
    )
)

let track = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }],
    closed = true,
    width = 6pt,
    fill = Color("dark2")
)
let sweep = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }, { center = [0pt, 0pt], sweep = 120deg }],
    width = 6pt,
    cap = "round",
    progress = turn,
    span = 0.25,
    fill = Color("orange3")
)

arch
track
sweep
<Animation>
    <Animation flow="sequence">
        {ribbon.create(duration = 1s)}
        {wait(400ms)}
        {ribbon.uncreate(duration = 1s)}
    </Animation>
    <Animation flow="sequence">
        {arch.scale_to(1.12, duration = 1.2s, ease = "smootherstep")}
        {arch.scale_to(1, duration = 1.2s, ease = "smootherstep")}
    </Animation>
    {animate(turn, to = 1, duration = 2.4s, ease = "linear")}
</Animation>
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
mut folder_size = 56pt

let folder = <Icon
    name="document-open-symbolic"
    set="adw"
    width={folder_size}
    fill="blue2"
    position={[-135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let mail = <Icon
    name="mail"
    set="fluent"
    variant="filled"
    w-56
    fill="light1"
    position={[0pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let star = <Icon
    name="star"
    set="material"
    variant="rounded"
    w-60
    bg-linear-to-br
    from-yellow1
    to-orange3
    position={[135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>

folder
mail
star

<Animation>
    <Animation flow="sequence">
        <Animation>
            {folder.shift([0pt, -28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(-14deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 84pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
        {wait(200ms)}
        <Animation>
            {folder.shift([0pt, 28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(0deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 56pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
    </Animation>
    <Animation flow="sequence" padding_start={250ms}>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 450ms, ease = "smootherstep")}
            {mail.scale_to(0.85, duration = 450ms, ease = "smootherstep")}
        </Animation>
        <Animation>
            {mail.shift([0pt, -48pt], duration = 650ms, ease = "spring")}
            {mail.scale_to(1.32, duration = 650ms, ease = "spring")}
            {mail.fill_to(Color("green2"), duration = 650ms)}
        </Animation>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 550ms, ease = "smootherstep")}
            {mail.scale_to(1, duration = 550ms, ease = "smootherstep")}
            {mail.fill_to(Color("light1"), duration = 550ms)}
        </Animation>
    </Animation>
    <Animation padding_start={450ms}>
        <Animation flow="sequence">
            <Animation>
                {star.shift([0pt, -26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1.4, duration = 750ms, ease = "smootherstep")}
            </Animation>
            <Animation>
                {star.shift([0pt, 26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1, duration = 750ms, ease = "smootherstep")}
            </Animation>
        </Animation>
        {star.rotate_to(360deg, duration = 1.5s, ease = "smootherstep")}
    </Animation>
</Animation>
```

| `set` | Danh mục | `variant` |
| --- | --- | --- |
| `"adw"` (mặc định) | Adwaita và GNOME Icon Development Kit | `"symbolic"` (hậu tố `-symbolic` tùy chọn trong `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (mặc định), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (mặc định), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Đặt một chiều (`width` hoặc `height`) để co giãn theo tỷ lệ, hoặc đặt cả hai để căn giữa biểu tượng bên trong khung đó trong khi vẫn giữ nguyên tỷ lệ khung hình. Bạn cũng có thể gọi `Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
