# Box và Bố cục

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

Khi các hộp thay đổi kích thước, `gap-10` giữ các ô ở hàng đầu tiên cách nhau 10 point.
`justify-between` phân bổ khoảng trống hiện có vào giữa các ô. Với
`justify-around`, khoảng trống ở hai đầu ngoài rộng bằng một nửa khoảng trống giữa các ô.

Trong các ví dụ co giãn, hai ô xanh lam và xanh lục giữ nguyên kích thước theo trục chính nhờ
`shrink-0`. Hai ô tím và cam bắt đầu từ kích thước `basis-*` và
co lại khi hết không gian. Khi có khoảng trống để mở rộng, ô cam nhận phần không gian
dư gấp đôi ô tím. Điều này làm thay đổi chiều rộng trong hàng và chiều cao trong cột.

Dùng [Animation](../animation.md) để sắp xếp thời điểm chạy các hành động. Khoảng cách (`gap`) và vùng đệm (`padding`) của nó sử dụng đơn vị thời lượng.

## Sắp xếp phần tử con

Mặc định, `Box` trong suốt và xếp chồng các phần tử con theo chiều dọc. Một `Box` thông thường sẽ lấp đầy chiều rộng hiện có và lấy chiều cao theo các phần tử con của nó. Dùng `flex-row` cho luồng ngang hoặc `flex-col` cho luồng flex dọc. Một hộp flex không khai báo chiều rộng sẽ co gọn vừa khít nội dung trong phạm vi chiều rộng hiện có. Thêm `w-full` để lấp đầy không gian đó.

| Thuộc tính hữu ích | Tác dụng |
| --- | --- |
| `gap-8`, `p-16` | Thêm khoảng cách giữa các phần tử con hoặc vùng đệm xung quanh nội dung. |
| `items-start`, `items-center`, `items-end` | Căn chỉnh các phần tử con theo trục vuông góc với hướng luồng. |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Phân bổ các phần tử con dọc theo hướng luồng. |
| `grow`, `shrink`, `basis-80` | Điều khiển cách một phần tử con sử dụng không gian hiện có. |
| `flex-wrap` | Bắt đầu hàng hoặc cột mới khi các phần tử con hết chỗ. |

## Định kích thước và vị trí phần tử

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

Ô đầu tiên giữ nguyên chiều rộng 66 point. Ô thứ hai bắt đầu từ kích thước cơ sở 48 point và mở rộng vào phần không gian dư. Ô thứ ba bắt đầu ở mức 28% chiều rộng nội dung của hàng. Ở hàng thứ hai, `flex-wrap` đưa các ô xuống dòng mới khi vùng chứa thu hẹp lại.

Dùng `w-240` hoặc `h-100` để đặt kích thước theo đơn vị point. Tương tự Tailwind, `w-full` là cách viết gọn của `width={100%}`. Nó sử dụng chiều rộng nội dung của phần tử cha sau khi trừ vùng đệm, hoặc chiều rộng khung vẽ đối với phần tử cấp cao nhất. Trong một hàng flex, nó có thể co lại để chia sẻ không gian với các phần tử cùng cấp. Dùng `shrink-0` khi phần tử bắt buộc phải giữ toàn bộ chiều rộng của mình.

Dùng `width={60%}` cho các tỷ lệ phần trăm khác hoặc `h-full` để lấp đầy chiều cao đã định sẵn của phần tử cha. Các thuộc tính khai báo tường minh sẽ ghi đè các lớp tiện ích.

Dùng `x_align={Align.Center}` hoặc `y_align={Align.End}` để căn chỉnh chính phần tử đó. `position={[x, y]}` dịch chuyển vị trí của phần tử. Một phần tử con có `absolute` có thể nằm đè lên các phần tử cùng cấp mà không chiếm không gian trong luồng bố cục. Để tạo hộp có cắt nội dung và cuộn được, xem phần [Cuộn](#scrolling).

## Vật liệu bề mặt

Một `Box` nhận thuộc tính `material` cùng với các thuộc tính bố cục thông thường.
`corner_style="continuous"` làm mềm phần chuyển tiếp từ mỗi cạnh thẳng
vào góc bo.

```ebi-demo-open
fn<sig> sheen(ctx: ShaderContext, sig sweep: Number, shade: Color, shine: Color): Color {
    let light = max(0, 1 - 4 * abs(ctx.u - 0.45 * ctx.v - sweep))
    return Rgb(
        lerp(shade.to_rgb().red, shine.to_rgb().red, light),
        lerp(shade.to_rgb().green, shine.to_rgb().green, light),
        lerp(shade.to_rgb().blue, shine.to_rgb().blue, light),
    )
}

mut progress = 0.12
sig sweep = -0.42 + 1.46 * progress
let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("yellow1").alpha(24%))
let press_example = <Box w-full h-108 rounded-18 corner_style="continuous" fill="purple5"/>
let highlight = sheen(sweep = sweep, shade = Color("dark4"), shine = Color("blue1"))

<Box w-full h-full p-14 gap-10 flex-row items-center fill="dark4">
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Glass</Text>
        <Box w-full h-108 rounded-14 flex-row items-center justify-center fill="dark3" overflow="hidden">
            <Box absolute w-full h-full p-6 gap-5 flex-row>
                <Box flex-1 h-full rounded-3 fill="orange1"/>
                <Box flex-1 h-full rounded-3 fill="blue2"/>
                <Box flex-1 h-full rounded-3 fill="green1"/>
                <Box flex-1 h-full rounded-3 fill="purple2"/>
                <Box flex-1 h-full rounded-3 fill="yellow1"/>
            </Box>
            <Box w-76% h-66% rounded-18 corner_style="continuous" material={glass}/>
        </Box>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Press ripple</Text>
        {press_example}
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader = highlight)}/>
    </Box>
</Box>

<Animation flow="parallel">
    {press_example.ripple(tint = Color("purple1").alpha(85%), origin = [0.27, 0.58], grain = 0.65)}
    {animate(progress, to = 1, duration = 1.8s, ease = "linear")}
</Animation>
wait(350ms)
```

- `Material.glass` lấy mẫu phần hình đã vẽ trước đó trong cùng một lớp. Nó khúc xạ
  và làm mờ phần nền phía sau. Viền sáng và cạnh vát tối phản ứng theo
  độ sáng của nền đã nhuộm màu. Đặt `blur` là độ lệch chuẩn Gaussian
  theo đơn vị point, và `refraction` là độ uốn khúc xạ tối đa theo đơn vị point.
  Thay đổi kênh alpha của màu nhuộm (`tint`) để điều chỉnh cường độ.
- `Material.shader` chạy một hàm GPU trực tiếp trên bề mặt hộp.
  Một đối số `sig` được ràng buộc sẽ tự động cập nhật shader khi tín hiệu thay đổi.
  Xem [Hàm GPU](../functions.md#gpu-functions) để biết các trường của `ShaderContext`.

### Giấy

`Material.paper` hiển thị các sợi mảnh và nhiễu chuyển sắc nhẹ trên một tờ giấy mịn.
Đặt `color` cho tông màu nền của tờ giấy, `grain` từ 0 đến 1 cho
độ rõ của vân bề mặt, và `scale` từ 0.01 đến 100 để chỉnh kích thước họa tiết.
Bề mặt giấy di chuyển và xoay cùng với hộp của nó.

Đặt `seed` là một số nguyên để có mẫu vân lặp lại cố định. Giá trị `seed` thập phân
sẽ pha trộn các mẫu lân cận. Tờ giấy xanh lam bên dưới tạo hoạt ảnh cho `seed` từ 0
đến 2 rồi quay lại.

```ebi-demo-open
let white = Material.paper()
let blue = Color("blue1")
mut seed = 0
sig blue_paper = Material.paper(color = blue, seed = seed)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Paper</Text>
        <Box w-full h-144 rounded-4 material={white}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Blue paper</Text>
        <Box w-full h-144 rounded-4 material={blue_paper}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-144 rounded-4 material={Material.eggshell(color = blue)}/>
    </Box>
</Box>

animate(seed, to = 2, duration = 3s, ease = "linear")
animate(seed, to = 0, duration = 3s, ease = "linear")
```

### Vỏ trứng

`Material.eggshell` tạo cho bề mặt lớp hoàn thiện sần mịn với sự biến thiên sắc độ
dịu nhẹ bên dưới các hạt sần. Mẫu bên phải dùng cùng màu xanh lam với tờ
giấy bên cạnh. Vỏ trứng nhận cùng các tham số điều khiển `color`, `grain` và `scale`.

### Đá cẩm thạch

`Material.marble` vẽ bề mặt đá có vân mềm mại. `color` và `vein` mặc định dùng màu
Adwaita `light1` và `light5`. `contrast` đặt độ rõ của đường vân từ 0 đến 1 và
mặc định là 0.35. `scale` đặt kích thước mẫu vân từ 0.01 đến 100, với
giá trị lớn hơn cho khoảng cách vân rộng hơn. Các đường vân giữ cố định theo hộp khi
nó di chuyển hoặc xoay.

```ebi-demo-open
let cool = Material.marble(color = Color("blue1"), vein = Color("blue5"), contrast = 0.65)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-128 rounded-8 material={Material.marble()}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Blue marble</Text>
        <Box w-full h-128 rounded-8 material={cool}/>
    </Box>
</Box>
```

### Nét gạch bóng

`Material.hatches` vẽ các bó nét mực mảnh chồng chéo lên nền tô của hộp.
Mặc định vẽ 50 nét trên mỗi 100 point, mỗi nét dày 0.45 point,
theo các hướng biến thiên quanh `45deg`. Thay đổi `density` để điều chỉnh
mật độ khoảng cách, `width` để chỉnh độ dày nét, và `length` để thay đổi tỷ lệ
độ dài bó nét. `roughness` làm biến thiên hướng nét từ 0 đến 1. Đặt
`crosshatch = false` để chỉ dùng một nhóm hướng duy nhất.

```ebi-demo-open
let ink = Color("dark4").alpha(72%)
<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-128 rounded-8 fill="light2" material={Material.hatches(color = ink)}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">One main angle</Text>
        <Box w-full h-128 rounded-8 fill="light2"
            material={Material.hatches(color = ink, crosshatch = false)}/>
    </Box>
</Box>
```

## Hiệu ứng gợn sóng

`box.ripple()` phát một làn sóng nhấn thoáng qua trên một hộp. Sóng bắt đầu tại
`origin`, mặc định là ở tâm. Dùng `[0, 0]` cho góc trên bên trái
hoặc `[1, 1]` cho góc dưới bên phải. Đặt `tint` để đổi màu và
`grain=0` để bỏ các hạt lấp lánh ở viền.

Mặc định hiệu ứng kéo dài `825ms` với pha nhấn `fast_out_slow_in` của Android
và pha nhả tuyến tính. Đặt `duration` để thay đổi tỷ lệ thời lượng cả hai pha, hoặc truyền
`ease` để điều khiển làn sóng trong toàn bộ hiệu ứng. Hàm làm mượt có thể là một
tên như `"linear"` hoặc một [Đường cong](../types/curves.md) vô hướng ánh xạ
thời gian chuẩn hóa sang tiến trình sóng từ 0 đến 1.

## Cuộn

Đặt `overflow` (hoặc `overflow_x` và `overflow_y`) trên một `Box` để cắt các phần tử con
và tạo hoạt ảnh cho vị trí cuộn:

- `"auto"` — hiển thị thanh cuộn khi nội dung tràn ra ngoài
- `"scroll"` — luôn hiển thị thanh cuộn
- `"hidden"` — cắt nội dung tràn và cuộn bằng mã lệnh
- `"visible"` — cho phép phần tử con vượt ra ngoài hộp (cả hai trục đều phải là `"visible"`)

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

Dùng `to` cho cả hai trục, `x` hoặc `y` cho một trục riêng lẻ, hoặc `line` / `range` với
[Mã nguồn](../code.md) (số dòng bắt đầu từ 1). Đặt `scroll={offset}` trên
nhiều khung nhìn và tạo hoạt ảnh cho `offset` bằng `animate(...)` để cuộn chúng đồng bộ với nhau.
