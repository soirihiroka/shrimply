# Bố cục

`Box` là vùng chứa bố cục đa năng và hình chữ nhật bo góc của Ebi. Nó sắp xếp các phần tử con theo luồng flexbox, cắt xén và cuộn nội dung tràn khung, đồng thời chia sẻ các tiện ích kiểu chữ, tràn khung và định kích thước với [Văn bản và Phông chữ](layout/text.md), [Mã nguồn](code.md) và [Toán học (TeX)](layout/tex.md).

Để xem các chất liệu bề mặt (`Material.*`) và hiệu ứng pixel GPU (`Effect`) trên hộp, hãy xem [Vật liệu và Hiệu ứng](graphics/materials-and-effects.md). Để sắp xếp các hành động theo thời gian bằng cùng mô hình luồng này, hãy xem [Hoạt ảnh](animation.md).

```ebi-demo-open
fn tiles(): List<Element> {
    return [
        <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-purple3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-orange3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-green3/>,
    ]
}

let row_count = 4
let label_height = 15pt
let section_gap = 5pt

fn caption(label: String): Element {
    return <Text text-sm height={label_height} fill="light1">{label}</Text>
}

mut compression = 0
sig row_width = 100% - 42% * compression
sig row_height = 32pt - 6pt * compression
sig column_width = 100% - 18% * compression
sig column_height = row_count * row_height + (row_count - 1) * (label_height + 2 * section_gap)

<Box w-94% h-244 p-10 gap-12 flex-row items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Box w-70% shrink-0 flex-col gap={section_gap}>
        {caption("Fixed gap")}
        <Box width={row_width} height={row_height} p-6 flex-row gap-10 items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space between")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-between items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space around")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-around items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Row growth")}
        <Box width={row_width} height={row_height} p-6 gap-10 flex-row rounded-8 bg-dark3>
            <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>
            <Box basis-48 grow h-full rounded-5 bg-purple3/>
            <Box basis-52 flex_grow={2} h-full rounded-5 bg-orange3/>
            <Box w-26 h-full shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
    <Box grow flex-col gap={section_gap}>
        {caption("Column growth")}
        <Box width={column_width} height={column_height} p-6 gap-6 flex-col items-center rounded-8 bg-dark3>
            <Box w-26 h-18 shrink-0 rounded-5 bg-blue3/>
            <Box w-26 basis-60 grow rounded-5 bg-purple3/>
            <Box w-26 basis-60 flex_grow={2} rounded-5 bg-orange3/>
            <Box w-26 h-18 shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
</Box>

wait(450ms)
animate(compression, to=1, duration=1100ms, ease="smootherstep")
wait(450ms)
animate(compression, to=0, duration=1100ms, ease="smootherstep")
```


## Sắp xếp phần tử con

Một `Box` thông thường trong suốt, lấp đầy chiều rộng khả dụng và xếp chồng các phần tử con theo chiều dọc. Thêm `flex-row` (hoặc `flex`) chuyển sang luồng flex ngang, còn `flex-col` chuyển sang luồng flex dọc. Một vùng chứa flex không có chiều rộng tường minh sẽ co lại vừa với nội dung của nó; thêm `w-full` khi cần nó trải hết phần tử cha.

| Tiện ích hoặc thuộc tính | Tác dụng |
| --- | --- |
| `flex-row` (`flex`), `flex-col` | Hướng flex ngang hoặc dọc (`flex_direction`). |
| `gap-8`, `p-16` | Khoảng cách giữa các phần tử con (`gap`) hoặc bên trong hộp (`padding`). |
| `items-start`, `items-center`, `items-end` | Căn chỉnh theo trục phụ (`align={Align.Center}`). |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Phân bố theo trục chính (`justify={Justify.SpaceBetween}`). |
| `grow`, `grow-0`, `shrink`, `shrink-0`, `basis-80`, `flex-1`, `flex-none` | Mở rộng, co lại và kích thước ban đầu trên trục chính (`flex_grow`, `flex_shrink`, `flex_basis`). |
| `flex-wrap` | Ngắt các phần tử con sang dòng mới khi hết chỗ (`wrap=true`). |

## Kích thước, căn chỉnh và vị trí

```ebi-demo-open
fn tile(width: Length, color: Color): Element {
    return <Box width={width} h-26 shrink-0 rounded-5 fill={color}/>
}

mut wrap_width = 100%

<Box w-94% p-12 gap-7 flex-col items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Text text-sm fill="light1">Fixed, growing, and percentage widths</Text>
    <Box w-full h-42 p-6 gap-6 flex-row rounded-8 bg-dark3>
        <Box w-66 h-full shrink-0 rounded-5 bg-blue4 flex-row items-center justify-center>
            <Text text-sm fill="light1">66pt</Text>
        </Box>
        <Box basis-48 grow h-full rounded-5 bg-purple4 flex-row items-center justify-center>
            <Text text-sm fill="light1">Grow</Text>
        </Box>
        <Box w-28% h-full rounded-5 bg-green5 flex-row items-center justify-center>
            <Text text-sm fill="light1">28%</Text>
        </Box>
    </Box>
    <Text text-sm fill="light1">Wrapping fixed-width tiles</Text>
    <Box width={wrap_width} p-6 gap-6 flex-row flex-wrap rounded-8 bg-dark3>
        {tile(50pt, Color("blue3"))}
        {tile(66pt, Color("purple3"))}
        {tile(42pt, Color("orange3"))}
        {tile(58pt, Color("green3"))}
        {tile(46pt, Color("red3"))}
        {tile(62pt, Color("yellow3"))}
    </Box>
</Box>

wait(600ms)
animate(wrap_width, to=55%, duration=900ms, ease="smootherstep")
wait(600ms)
animate(wrap_width, to=100%, duration=900ms, ease="smootherstep")
```

- `w-240` và `h-100` đặt kích thước theo điểm (point). `w-full` và `h-full` mở rộng đến `100%` hộp nội dung của phần tử cha (hoặc khung vẽ ở cấp cao nhất); thêm `shrink-0` trong hàng flex để ngăn co lại. Các tiện ích phần trăm như `w-28%` cũng hoạt động trực tiếp trên thẻ.
- `x_align={Align.Center}` và `y_align={Align.End}` neo phần tử trong ô của nó, còn `position={[x, y]}` dịch chuyển phần tử theo độ dài hoặc phần trăm.
- `absolute` (`position_mode="absolute"`) xếp chồng phần tử mà không chiếm chỗ trong luồng của phần tử cha (mặc định là `relative`).
- Gọi `bg(Color("dark5"))` (kể cả với màu phản ứng `sig`) để đặt màu nền cho cảnh; dùng `bg(Color("transparent"))` để ghép trong suốt lên các rãnh bên dưới trong Shrimply.

## Tiện ích định kiểu

Các thẻ XML chấp nhận các thuộc tính tiện ích ngắn gọn được chuyển trực tiếp thành tham số có kiểu của phần tử. Các thuộc tính tường minh `name={value}` luôn ghi đè giá trị mặc định của tiện ích.

| Nhóm | Tiện ích | Tương đương với |
| --- | --- | --- |
| Mẫu bề mặt sẵn | `card`, `raised`, `pill`, `suggested`, `destructive` | Các giá trị `radius`, `fill` và `padding` cấu hình sẵn (`card` = bo góc/đệm 12pt trên nền `card_bg_dark`; `pill` = bo góc toàn phần + đệm 8pt). |
| Bán kính bo góc | `rounded-none`, `rounded-sm` (4pt), `rounded` (8pt), `rounded-lg` (12pt), `rounded-xl` (18pt), `rounded-full`, `rounded-N` | `radius` theo điểm (hoặc `"full"`). Kết hợp với `corner_style="continuous"` trên `Box` để tạo góc squircle. |
| Màu tô và chuyển sắc | `bg-COLOR`, `bg-linear-to-{t,tr,r,br,b,bl,l,tl}` + `from-*` / `via-*` / `to-*` | Màu tô đặc `fill` hoặc `LinearGradient`; xem [Màu sắc và Chuyển sắc](graphics.md#linear-gradients). |
| Viền | `border` (1pt), `border-N`, `border-COLOR` | `border_width` theo điểm và `border_color`. |
| Kích thước và khoảng cách | `w-N`, `w-N%`, `w-full`, `h-N`, `h-N%`, `h-full`, `basis-N`, `p-N`, `gap-N` | `width`, `height`, `flex_basis`, `padding` và `gap`. |
| Kiểu chữ | `text-sm` (12pt), `text-base` (16pt), `text-lg` (20pt), `text-xl` (24pt), `title` (32pt), `text-COLOR` | `font_size` và `fill` của văn bản; xem [Văn bản và Phông chữ](layout/text.md). |
| Ngắt dòng và tràn khung | `whitespace-*`, `wrap-*`, `overflow-*`, `overflow-x-*`, `overflow-y-*` | Quy tắc ngắt dòng văn bản và cắt xén khi cuộn. |

## Tràn khung và cuộn

Đặt `overflow` (hoặc `overflow_x` và `overflow_y`) trên một `Box` để cắt xén phần tử con và tạo hoạt ảnh vị trí cuộn:

- `"auto"`: hiện thanh cuộn khi nội dung tràn ra ngoài
- `"scroll"`: luôn hiện thanh cuộn
- `"hidden"`: cắt xén nội dung và cuộn bằng mã mà không hiện thanh cuộn
- `"visible"`: cho phép phần tử con vượt ra ngoài hộp (cả hai trục đều phải là `"visible"`)

```ebi-demo-open
fn Row(label: String, color: String): Element {
    return <Box shrink-0 p-12 rounded-lg fill={Color(color)}>
        <Text text-lg>{label}</Text>
    </Box>
}

let viewport = <Box w-54% h-52% flex-col p-10 gap-8 rounded-xl bg-card_bg_dark
    overflow-y-auto x_align={Align.Center} y_align={Align.Center}>
    {Row("01 · Start", "blue4")}
    {Row("02 · Keep going", "purple4")}
    {Row("03 · Almost there", "green5")}
    {Row("04 · End", "orange5")}
</Box>
viewport
wait(400ms)
viewport.scroll_to(y=100%, duration=1.3s, ease="smootherstep")
wait(400ms)
viewport.scroll_to(y=0%, duration=1.3s, ease="smootherstep")
```

```ebi-signature
view.scroll_to(
    to?: List<Length, 2> | List<Percent, 2>,
    x?: Length | Percent, y?: Length | Percent,
    line?: Number, range?: CodeRange,
    align: "nearest" | "start" | "center" | "end" = "nearest",
    duration: Duration = 300ms, ease: Easing = "spring"
): Animation
```

Truyền `to` cho cả hai trục, `x` hoặc `y` cho một trục đơn lẻ, hoặc `line` / `range` trên khối [Mã nguồn](code.md) (số dòng bắt đầu từ 1). Ràng buộc `scroll={offset}` trên nhiều khung nhìn và tạo hoạt ảnh cho `offset` bằng `animate(...)` để cuộn đồng bộ chúng.

## Gắn neo và truy vấn bố cục

Dùng `Attach` để giữ một chú thích, huy hiệu hoặc nhãn luôn gắn với phần tử khác khi phần tử đó di chuyển, đổi kích thước hoặc xoay:

```ebi-signature
Attach(
    target: Element,
    child: Element,
    at: List<Percent, 2> = [50%, 50%],
    origin: List<Percent, 2> = [50%, 50%],
    offset: List<Length, 2> = [0pt, 0pt]
): Element
```

`Attach(card, badge, at=[50%, 0%], origin=[50%, 100%], offset=[0pt, -6pt])` đặt điểm giữa dưới của `badge` cao hơn điểm giữa trên của `card` 6 điểm dựa trên khung bao thẳng trục sau khi bố cục và xoay (không tính các phần tử con tràn khung) và gắn cả hai phần tử vào cảnh. Giữ `child.position` bằng 0 và tạo hoạt ảnh cho `offset` để dịch chuyển tương đối. Để xem bản demo trực tiếp kết hợp `Attach` với máy quay 2D lia ngang, hãy xem [Cảnh 2D và 3D](elements/scenes.md#2d-scenes-and-cameras).

Để kiểm tra hình học bố cục tĩnh ban đầu trước khi gắn vào cảnh (không tính các rãnh hoạt ảnh):

| Hàm | Giá trị trả về |
| --- | --- |
| `element_bounds(item, within=group)` | Các điểm `{min, max}` tương đối so với tâm khung vẽ. |
| `element_anchor(item, at=[50%, 50%], within=group)` | Điểm tại vị trí neo theo phần trăm trên khung bao của `item`. |
| `local_to_world(item, point, within=group)` | Ánh xạ từ tọa độ cục bộ của `item` (gốc góc trên bên trái đối với `Box`) sang tọa độ khung vẽ. |
| `world_to_local(item, point, within=group)` | Ánh xạ ngược từ tọa độ khung vẽ sang tọa độ cục bộ của `item`. |

Bỏ qua `within` sẽ bố cục `item` một cách độc lập.
