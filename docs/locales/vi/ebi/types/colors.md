# Màu sắc

```ebi-demo-open
mut amount = 0
let warm = Color("orange3")
let cool = Color("blue3")
sig sample = warm.mix(other=cool, amount=amount, space="oklch")
bg(sample.with_lightness(0.25))

<Box w-full flex-row justify-center gap-12 y_align={Align.Center}>
    <Box w-76 h-76 rounded-lg fill={warm}/>
    <Box w-124 h-76 rounded-lg fill={sample}/>
    <Box w-76 h-76 rounded-lg fill={cool}/>
</Box>
animate(amount, to=1, duration=1.8s, ease="smootherstep")
animate(amount, to=0, duration=1.8s, ease="smootherstep")
```

Ô màu ở giữa chuyển dần giữa hai màu cố định. Cùng tín hiệu đó tạo màu nền với độ sáng thấp hơn. Hãy đổi không gian pha trộn sang `"srgb"` hoặc `"oklab"` và so sánh điểm chính giữa.

## Hàm khởi tạo

Trong các chữ ký hàm, `Gamut` là viết tắt của `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` chấp nhận tên màu Adwaita/CSS và các chuỗi màu CSS, chẳng hạn như `"blue3"`,
`"#3584e4"` hoặc `"transparent"`. Các giá trị RGB, độ bão hòa, độ sáng, giá trị (value) và alpha
nằm trong khoảng 0..1. Thành phần `a`/`b` của OKLab có dấu; độ sắc (chroma) là số không âm. Góc sử dụng
các đơn vị như `210deg`.

## Pha trộn hai màu

Gọi trên một giá trị `Color`:

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: "chroma" | "clip" | "error" = "chroma"
): Color
```

`amount` là tỉ lệ của `other`: 0 trả về `color`, 1 trả về `other`;
0.5 pha trộn ở mức một nửa. Giá trị này phải nằm trong khoảng 0..1.

`space` chọn cách tính màu trung gian

| Giá trị | Ý nghĩa |
| --- | --- |
| `"oklab"` | Pha trộn độ sáng cảm nhận và các trục màu; là giá trị mặc định. |
| `"oklch"` | Pha trộn độ sáng, độ sắc và sắc độ; `hue` chọn đường đi theo góc. |
| `"linear-rgb"` | Pha trộn các kênh RGB trong ánh sáng tuyến tính. |
| `"srgb"` | Pha trộn trực tiếp các kênh RGB hiển thị đã mã hóa. |

Đối với các màu nằm ngoài dải màu sRGB hiển thị, `gamut="chroma"` giảm độ sắc trong khi
vẫn giữ nguyên độ sáng và sắc độ, `"clip"` giới hạn cứng các kênh RGB và `"error"`
báo lỗi. Tùy chọn tương tự áp dụng cho các hàm khởi tạo và thao tác điều chỉnh OKLab/OKLCH.

## Điều chỉnh và đo lường

```ebi-signature
color.alpha(alpha: Number | Percent): Color
color.with_lightness(lightness: Number, gamut: Gamut = "chroma"): Color
color.with_chroma(chroma: Number, gamut: Gamut = "chroma"): Color
color.with_hue(hue: Angle, gamut: Gamut = "chroma"): Color
color.rotate_hue(angle: Angle, gamut: Gamut = "chroma"): Color
color.over(background: Color): Color
color.luminance(): Number
color.contrast(other: Color): Number
color.distance(other: Color): Number
```

`Color("blue1").alpha(50%)` đặt độ mờ đục thành một nửa. Đối số nhận
một số từ 0 đến 1 hoặc phần trăm từ 0% đến 100%. `with_alpha` là tên gọi thay thế.

Các điều chỉnh theo cảm nhận thị giác dùng OKLCH. `over` ghép lớp trong ánh sáng tuyến tính. `luminance` là
độ chói tương đối trong ánh sáng tuyến tính; `contrast` trả về tỉ lệ tương phản và
yêu cầu các màu đục hoàn toàn.
`distance` là khoảng cách Euclid trong OKLab, không tính kênh alpha.

## Chuyển đổi

Mỗi phương thức trả về một bản ghi với các trường được liệt kê:

```ebi-signature
color.to_rgb(): {red: Number, green: Number, blue: Number, alpha: Number}
color.to_hsl(): {hue: Angle, saturation: Number, lightness: Number, alpha: Number}
color.to_hsv(): {hue: Angle, saturation: Number, value: Number, alpha: Number}
color.to_oklab(): {lightness: Number, a: Number, b: Number, alpha: Number}
color.to_oklch(): {lightness: Number, chroma: Number, hue: Angle, alpha: Number}
```

Các thao tác màu sắc đều chấp nhận tín hiệu; xem [Biến](../variables.md). Bảng màu texture dùng
cùng quy tắc pha trộn; xem [Texture](textures.md).
