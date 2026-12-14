# Bắt đầu nhanh

Ebi (**Expression-based Interpreter** — Trình thông dịch dựa trên biểu thức) là ngôn ngữ của Shrimply dành cho đồ họa chuyển động theo thủ tục và biểu thức thuộc tính.

```ebi-demo-open
let remote_fonts = reflect(false, label="Remote font")
let sans = remote_fonts ? Font(["Noto Sans JP", "sans-serif"]) : Font(["sans-serif"])
let greeting = reflect("Hello World")
let title = <Text font={sans} font_size={72pt} font_weight={650} fill="light1">{greeting}</Text>

let seed = 51

fn launch_position(rng: Random): List<Percent, 2> {
    let side = rng.choose(0, [-1, 1])
    let x = rng.integer(1, min = 30, max = 55) * 1%
    let offscreen_y = 120%
    return [side * x, offscreen_y]
}

let blue_rng = Random(seed)
let orange_rng = Random(seed + 1)
let paper_rng = Random(seed + 2)
let green_rng = Random(seed + 3)
let eggshell_rng = Random(seed + 4)
let blue_start = launch_position(blue_rng)
let orange_start = launch_position(orange_rng)
let paper_start = launch_position(paper_rng)
let green_start = launch_position(green_rng)
let eggshell_start = launch_position(eggshell_rng)

let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("blue1").alpha(32%))
let paper = Material.paper(color = Color("light2"), grain = 0.7)
let eggshell = Material.eggshell(color = Color("purple1"))
let marble = Material.marble(color = Color("green1"), vein = Color("green5"), contrast = 0.65, scale = 0.7)
let hatches = Material.hatches(color = Color("orange5").alpha(80%))
let rest_radius = 40pt
mut tonal_radius = rest_radius
let blue = <Box position={blue_start} w-126 h-126 rounded-32 corner_style="continuous" material={glass}
    x_align={Align.Center} y_align={Align.Center}/>
let orange = <Box position={orange_start} w-150 h-84 radius={tonal_radius}
    fill="orange1" material={hatches} rotation={-24deg} x_align={Align.Center} y_align={Align.Center}/>
let sheet = <Box position={paper_start} w-114 h-66 rounded-2 material={paper}
    rotation={24deg} x_align={Align.Center} y_align={Align.Center}/>
let green = <Box position={green_start} w-96 h-96 rounded-full material={marble}
    x_align={Align.Center} y_align={Align.Center}/>
let painted = <Box position={eggshell_start} w-92 h-68 rounded-10 material={eggshell}
    x_align={Align.Center} y_align={Align.Center}/>

let shapes = [painted, orange, sheet, green]
shapes.fade_out(duration = 0s)
# Draw the lens above the shapes and keep the title above the lens.
blue.fade_out(duration = 0s)

title.write(duration = 800ms)
wait(550ms)
title.edit("Hello Ebi!", animation = "type", duration = 550ms)

wait(100ms)
if remote_fonts {
    let fonts = [
        Font(["Lobster", "sans-serif"]),
        Font(["Playfair Display", "serif"]),
        Font(["Bricolage Grotesque", "sans-serif"]),
        Font(["Rubik", "sans-serif"])
    ]
    for font in fonts {
        title.edit(font = font)
        wait(100ms)
    }
    title.edit(font = sans)
} else {
    wait(400ms)
}
wait(80ms)

let longest_flight = 880ms
let stagger = 80ms

fn toss(shape: Element, start: List<Percent, 2>, rng: Random, delay: Duration): Animation {
    let flight = rng.integer(3, min = 720, max = longest_flight / 1ms) * 1ms
    let end_x = -start[0] * rng.integer(4, min = 7, max = 11) / 10
    let apex = rng.number(5, min = -32%, max = -15%)
    let turn = rng.number(6, min = -100deg, max = 100deg)
    # Short time handles leave more of the flight near the apex.
    let distance = end_x - start[0]
    let handle_time = flight / 16
    let lift = (apex - start[1]) * 4 / 3
    let path = Curve(keys = [
        Keyframe(time = 0s, value = start, tangents = "manual",
            handle_out = {
                time = handle_time,
                value = [distance / 4, lift]
            }),
        Keyframe(time = flight, value = [end_x, start[1]], tangents = "manual",
            handle_in = {
                time = -handle_time,
                value = [-distance / 8, lift]
            })
    ])
    return <Animation offset={delay}>
        {shape.fade_in(duration = 0s)}
        {shape.move_to(path)}
        {shape.rotate_to(turn, duration = flight, ease = "linear")}
        <Animation offset={flight}>
            {shape.fade_out(duration = 0s)}
        </Animation>
    </Animation>
}

<Animation duration={longest_flight + 3 * stagger}>
    {toss(painted, eggshell_start, eggshell_rng, 0ms)}
    {toss(orange, orange_start, orange_rng, stagger)}
    {toss(sheet, paper_start, paper_rng, 2 * stagger)}
    {toss(green, green_start, green_rng, 3 * stagger)}
    {toss(blue, blue_start, blue_rng, 2 * stagger)}
    <Animation offset={stagger} flow="sequence">
        {animate(tonal_radius, to = 12pt, duration = 230ms)}
        {animate(tonal_radius, to = rest_radius, duration = 430ms)}
    </Animation>
</Animation>
wait(290ms)
title.uncreate(duration = 700ms)
wait(200ms)
```

## Thử nghiệm trong playground

- Sử dụng điều khiển **Greeting** để thay đổi văn bản mở đầu, hoặc chỉnh sửa
  chuỗi thay thế trong `title.edit("Hello Ebi!", ...)`.
- Bật/tắt **Remote font** để tải xuống và luân chuyển qua các phông chữ web
  trên tiêu đề.
- Thay đổi `seed` để tạo ra một bộ hướng phóng, đường cung và độ xoay mới có
  thể lặp lại được.
- Điều chỉnh giá trị alpha trên `Color("blue1").alpha(32%)` trong `glass` để
  thay đổi mức độ thấu kính xanh dương nhuộm màu các hình khối đi qua phía sau nó.

## Những gì cảnh này sử dụng

- **Đầu vào phản chiếu và biến có hoạt ảnh:** `reflect(...)` hiển thị
  **Remote font** (với `label` tường minh) và **Greeting** (được gắn nhãn tự
  động từ tên biến `greeting`) trong playground và trình kiểm tra của Shrimply,
  trong khi `mut tonal_radius` điều khiển bán kính bo góc của hình khối màu cam
  ngay giữa quỹ đạo bay. Xem [Biến](variables.md).
- **Tính ngẫu nhiên tất định:** `Random(seed)` tạo ra vị trí, thời lượng và góc
  xoay có thể lặp lại giống hệt nhau giữa các lần kết xuất. Xem
  [Giá trị ngẫu nhiên](types.md#random-values).
- **Phần tử và vật liệu bề mặt:** Các phần tử `<Text>` và `<Box>` kết hợp cú
  pháp thẻ XML với `Material.glass`, `Material.hatches`, `Material.paper`,
  `Material.eggshell` và `Material.marble`. Xem
  [Vật liệu bề mặt](elements/box.md#surface-materials).
- **Đường cong và bố cục dòng thời gian:** `toss(...)` xây dựng một `Curve`
  gồm các `Keyframe` với tiếp tuyến thủ công và trả về một nhóm `<Animation>` có
  thể tái sử dụng, chạy song song có độ trễ nối tiếp trong một khung thời gian cố
  định. Xem [Đường cong](types/curves.md) và [Hoạt ảnh](animation.md).

## Sử dụng trong Shrimply

Lưu kịch bản dưới tên `hello.ebi` và kéo thả vào một rãnh video. Khi bạn lưu tệp,
clip sẽ tự động tải lại và các đầu vào phản chiếu sẽ xuất hiện trong trình kiểm
tra. Để kiểm tra hoặc kết xuất cảnh từ dòng lệnh, hãy xem [Ebi CLI](cli.md).

## Bước tiếp theo

1. [Cú pháp](syntax.md) — câu lệnh, câu lệnh điều kiện, `match`, vòng lặp, mô-đun và lời gọi bằng thẻ XML.
2. [Biến](variables.md) — `let`, `mut`, `sig` và đầu vào `reflect(...)`.
3. [Hàm](functions.md) — quyền hạn, áp dụng từng phần, mệnh đề có điều kiện bảo vệ và hàm GPU.
4. [Kiểu dữ liệu](types.md) — đơn vị, tập hợp, DataFrames, SQL, màu sắc, đường cong và kết cấu.
5. [Phần tử](elements.md) và [Hoạt ảnh](animation.md) — bố cục, đa phương tiện, biểu đồ, cảnh 3D và sắp xếp dòng thời gian.
