# Hàm

Khai báo hàm với các tham số có kiểu và kiểu trả về, sau đó gọi hàm theo tên
hoặc bằng [cú pháp thẻ XML](syntax.md#xml-tag-syntax).

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

Hàm tổng quát (generic) hỗ trợ kiểu mặc định cho tham số kiểu (`<T = Data>`) và
ràng buộc kiểu (`<T: Numeric>`). Bạn có thể truyền đối số kiểu theo đúng thứ tự
khai báo hoặc đặt tên cho chúng, chẳng hạn `choose<Right = String>(...)`. Các
đối số theo vị trí phải đứng trước đối số có tên. Đối số kiểu bị lược bỏ vẫn có
thể được suy luận tự động hoặc lấy giá trị mặc định đã khai báo. Bí danh kiểu
tổng quát cũng chấp nhận đối số có tên.

## Hàm thuần túy và quyền hạn

Mặc định các hàm là thuần túy: chúng có thể đọc đối số của mình, các giá trị
`let` bất biến ở phạm vi ngoài và gọi các hàm trợ giúp thuần túy, đồng thời có
thể thay đổi các biến tạm cục bộ. Để đọc hoặc ghi trạng thái bên ngoài, nhận tín
hiệu động hoặc đọc tài nguyên ngoài, bạn cần khai báo quyền hạn tường minh trên
hàm:

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` cho phép tham số khả biến và các thao tác ghi có thể quan sát được từ bên ngoài.
- `sig` cho phép tham số tín hiệu động và giá trị trả về kiểu tín hiệu.
- `ref` cho phép đọc trạng thái khả biến/tín hiệu bên ngoài hoặc tài nguyên bên ngoài.

Quyền hạn là một phần trong kiểu của hàm (như `fn (value: Number): Number` hay
`fn<ref> (): Number`), và hàm gọi phải có đủ mọi quyền hạn mà các hàm nó gọi yêu
cầu. Biểu thức kiểm chứng logic `assert(condition, message=...)` và các truy vấn
dữ liệu chỉ đọc đều là thuần túy.

## Tham số và giá trị trả về kiểu tín hiệu

Một tham số thông thường lấy mẫu giá trị hiện tại ngay lúc gọi hàm. Đánh dấu
tham số và kiểu trả về bằng `sig` (đồng thời cấp quyền `<sig>` cho hàm) để giữ
cho giá trị luôn cập nhật động:

```ebi
fn<sig> twice(sig value: Number): sig Number {
    return value * 2
}

mut count = 1
sig doubled = twice(count)
let saved = doubled
count = 2
assert(doubled == 4)
assert(saved == 2)
```

Tham số `sig` cũng chấp nhận hằng số. Viết `: sig List<Number>` để trả về một
danh sách động.

## Hàm ẩn danh

Hàm ẩn danh sử dụng cùng cú pháp tham số và kiểu trả về có kiểu, đồng thời giữ
lại các biến trong phạm vi từ vựng bao quanh:

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## Áp dụng từng phần

Truyền một hoặc nhiều đối số có tên cho một hàm đơn mệnh đề trong khi vẫn để mở
ít nhất một đối số bắt buộc để tạo ra một hàm mới nhận các tham số còn lại. Ebi
kiểm tra kiểu các đối số đã gắn ngay lập tức. Khi tất cả đối số bắt buộc đã được
cung cấp, Ebi sẽ gọi hàm và điền giá trị mặc định cho các tham số tùy chọn bị
lược bỏ.

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

Các đối số thông thường được gắn sẽ được lấy mẫu tại thời điểm tạo hàm từng
phần, trong khi các tham số `sig` được gắn vẫn giữ trạng thái động. Hàm áp dụng
từng phần có thể được truyền như đối số, trả về, lưu trong bản ghi hay danh sách,
hoặc truyền vào [hàm GPU](#gpu-functions).

## Mệnh đề hàm có điều kiện bảo vệ

Một hàm có thể khai báo nhiều mệnh đề rời nhau, được chọn dựa trên chuỗi hằng
hoặc điều kiện tinh chỉnh số học:

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int` là dạng tinh chỉnh số nguyên của `Number`. Các phép so sánh yêu cầu đơn vị
khớp nhau (chẳng hạn `Duration <= 1s`). Miền giá trị của các mệnh đề phải có thể
chứng minh là rời nhau hoàn toàn — các mệnh đề chồng chéo sẽ gây lỗi biên dịch
thay vì được giải quyết theo thứ tự trong mã nguồn.

## Tài liệu hàm

Đặt các dòng chú thích `#` hoặc `##` liên tiếp ngay phía trên phần khai báo hàm
để viết tài liệu cho nó. Máy chủ ngôn ngữ (language server) sẽ hiển thị bản tóm
tắt Markdown khi di chuột, tự động hoàn thành và gợi ý chữ ký hàm. Dùng `@param`
cho tham số, `@returns` cho kết quả trả về và `@example` cho ví dụ:

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

Viết chú thích tài liệu riêng phía trên từng mệnh đề nạp chồng để mô tả mỗi mệnh
đề.

## Hàm GPU

Một hàm Ebi nhận `ctx: ShaderContext` và trả về `Color` có thể chạy trên GPU
trên từng texel thông qua `ShaderTexture` hoặc `Material.shader`. Sử dụng
[áp dụng từng phần](#partial-application) để gắn các uniform và tham số `sig`
động theo tên:

```ebi-demo-open
fn<sig> rings(ctx: ShaderContext, sig phase: Number, shadow: Color, tint: Color): Color {
    let x = ctx.aspect * (2 * ctx.u - 1) - 0.26 * cos(phase)
    let y = 2 * ctx.v - 1 - 0.26 * sin(phase)
    let distance = hypot(x, y)
    let wave = 0.5 + 0.5 * cos(20 * distance - 3 * phase)
    let glow = wave * wave / (1 + 1.15 * distance * distance)
    return Rgb(
        lerp(shadow.to_rgb().red, tint.to_rgb().red, glow),
        lerp(shadow.to_rgb().green, tint.to_rgb().green, glow),
        lerp(shadow.to_rgb().blue, tint.to_rgb().blue, glow),
    )
}

fn<sig> plasma(ctx: ShaderContext, sig phase: Number): Color {
    let x = ctx.aspect * (2 * ctx.u - 1)
    let y = 2 * ctx.v - 1
    let flow_x = x + 0.38 * sin(2 * y + 0.95 * cos(3 * x + phase))
    let flow_y = y + 0.33 * cos(2.4 * x - 0.95 * sin(3 * y - phase))
    let current = sin(3.8 * flow_x + 2.6 * flow_y + 1.4 * sin(2.7 * flow_y - phase))
    let shear = cos(1.7 * flow_x - 4.6 * flow_y + 1.2 * sin(2.1 * flow_x + phase))
    let seam = sin(4.5 * flow_y + 2.4 * flow_x + 1.6 * current)
    let glow = 0.5 + 0.24 * current + 0.18 * shear + 0.08 * seam
    let rim = 1 - abs(seam)
    let hue = TAU * (0.56 + 0.89 * glow - 0.21 * shear)
    let highlight = glow * glow * (0.6 * glow + 0.18 * rim * rim)
    let chroma = 0.5 * glow * (1 - highlight)
    return Rgb(
        highlight + chroma * (1 + cos(hue)),
        highlight + chroma * (1 + cos(hue - TAU / 3)),
        highlight + chroma * (1 + cos(hue + TAU / 3)),
    )
}

mut progress = 0
sig phase = TAU * progress
let ripple_shader = rings(phase = phase, shadow = Color("dark4"), tint = Color("blue1"))
let plasma_shader = plasma(phase = phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = plasma_shader)}/>
    </Box>
</Box>
animate(progress, to = 1, duration = 6s, ease = "linear")
```

### `ShaderContext` và tập con được hỗ trợ

- `ctx.u`, `ctx.v` và `ctx.uv` cung cấp tọa độ chuẩn hóa tính từ góc trên bên trái.
- `ctx.resolution` cung cấp kích thước kết cấu theo pixel, `ctx.aspect` là tỷ lệ
  chiều rộng chia chiều cao, và `ctx.dpi` là DPI của khung nhìn.
- Các đối số đã gắn vẫn được kiểm tra kiểu; các tham số `sig` được gắn sẽ được
  lấy mẫu ở mỗi khung hình và tự động cập nhật kết cấu GPU.
- Bỏ qua `size` trên `ShaderTexture` để khớp kích thước pixel của khung `Image`,
  hoặc truyền `size` cho một [Kết cấu](types/textures.md) có độ phân giải cố định.
- Các kiểu đầu vào gắn kèm được hỗ trợ: `Number` không đơn vị, `Bool`, `Color`
  và danh sách số có kích thước cố định.
- Các cấu trúc thân hàm được hỗ trợ: phép toán số học, phép so sánh, `let`,
  `if`, `return`, truy cập chỉ mục hằng trên danh sách, `Rgb`, hằng `Color`, đọc
  kênh màu RGB, các hàm toán học được hỗ trợ và lời gọi trực tiếp đến hàm trợ
  giúp thuần túy. Đánh giá trên GPU dùng số thực dấu phẩy động 32-bit; hãy trả
  về các kênh màu hữu hạn đã chuẩn hóa.

### Toán học trên CPU và GPU

Mã Ebi thông thường cùng các shader kết cấu, vật liệu, đỉnh (vertex) và mảnh
(fragment) dùng chung các phép toán vô hướng và vectơ. Phép toán vô hướng bao
gồm `fract`, `lerp`, `smoothstep`, `clamp` và lượng giác. Phép toán vectơ bao
gồm `dot`, `norm`, `normalize` và `cross`. Dùng danh sách có độ dài cố định từ
hai đến bốn số cho vectơ trong shader và ba số cho `cross`. Chuẩn hóa vectơ
không sẽ trả về không.

Cả hai hàm nhiễu gradient đều nhận một `List<Number, 2>` gồm hai phần tử và trả
về `[value, dx, dy]`, trong đó `dx` và `dy` là các đạo hàm riêng giải tích theo
tọa độ đầu vào. Bạn có thể dùng chúng trong mã Ebi thông thường cũng như trong
vertex shader và fragment shader của lưới 3D.

| Hàm | Lưới và phép nội suy |
| --- | --- |
| `perlin_noise([x, y])` | Nhiễu Perlin cải tiến với nội suy bậc năm trên lưới vuông. |
| `simplex_noise([x, y])` | Nhiễu gradient Simplex với suy giảm xuyên tâm trên lưới tam giác. |

### Xuất WGSL

`shader_wgsl(shader = ripple_shader)` trả về mã nguồn compute shader WGSL được
sinh ra mà không cần chạy lượt GPU. Máy chủ WebGPU gắn một kết cấu lưu trữ RGBA8
tại group 0 binding 0 và điều phối theo nhóm làm việc (workgroup) 8×8. Binding 1
là bộ đệm chỉ đọc chứa các số thực 32-bit đóng gói liên tiếp, bắt đầu bằng DPI
và tiếp theo là các đối số đã gắn tại các độ lệch được ghi rõ trong mã nguồn
sinh ra (`Bool` dùng 0/1; `Color` dùng các kênh sRGBA không nhân sẵn alpha).
