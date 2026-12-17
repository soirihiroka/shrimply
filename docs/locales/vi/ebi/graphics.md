# Màu sắc và Chuyển sắc

Ebi biểu diễn màu sắc trong các không gian màu cảm nhận và không gian màu hiển thị, đồng thời tô các phần tử bằng giá trị `Color` đơn sắc hoặc màu tô `LinearGradient` nhiều điểm dừng.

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

## Hàm khởi tạo màu

Trong các chữ ký bên dưới, `Gamut` đại diện cho `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` chấp nhận tên bảng màu Adwaita (`blue1`–`blue5`, `green1`–`green5`, `yellow1`–`yellow5`, `orange1`–`orange5`, `red1`–`red5`, `purple1`–`purple5`, `brown1`–`brown5`, `light1`–`light5`, `dark1`–`dark5`), tên màu CSS, chuỗi hex như `"#3584e4"` và `"transparent"`. Các kênh RGB, độ bão hòa, độ sáng, giá trị (value) và alpha nằm trong khoảng `0..1`. Thành phần `a`/`b` của OKLab có dấu, độ sắc (chroma) không âm và góc sử dụng các đơn vị như `210deg`.

## Pha trộn màu

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: Gamut = "chroma"
): Color
```

`amount` là tỉ lệ của `other` trong `0..1` (`0` trả về `color`, `1` trả về `other`).

| `space` | Nội suy |
| --- | --- |
| `"oklab"` | Độ sáng cảm nhận và các trục màu đối lập (mặc định). |
| `"oklch"` | Độ sáng cảm nhận, độ sắc và sắc độ (`hue` chọn chiều cung tròn). |
| `"linear-rgb"` | Các kênh RGB vật lý trong ánh sáng tuyến tính. |
| `"srgb"` | Các kênh sRGB đã mã hóa cho hiển thị. |

Đối với các kết quả nằm ngoài dải màu (out-of-gamut), `gamut="chroma"` giảm độ sắc trong khi vẫn giữ nguyên độ sáng và sắc độ, `"clip"` giới hạn cứng các kênh RGB và `"error"` báo lỗi.

## Điều chỉnh và chuyển đổi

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

- `alpha` (tên gọi thay thế `with_alpha`) nhận `0..1` hoặc `0%..100%`.
- `with_lightness`, `with_chroma`, `with_hue` và `rotate_hue` hoạt động trong không gian OKLCH.
- `over` ghép lớp trong ánh sáng tuyến tính; `luminance` trả về độ chói tương đối trong ánh sáng tuyến tính; `contrast` trả về tỉ lệ tương phản giữa hai màu đục; `distance` trả về khoảng cách Euclid trong OKLab (bỏ qua alpha).

Chuyển đổi một `Color` thành bản ghi các kênh bằng `color.to_rgb()`, `color.to_hsl()`, `color.to_hsv()`, `color.to_oklab()` hoặc `color.to_oklch()`.

## Chuyển sắc tuyến tính

Các phần tử chấp nhận `fill` (`Box`, `Text`, `Path`, `Icon`) cũng chấp nhận `LinearGradient`, thông qua tiện ích thẻ hoặc thuộc tính `fill={LinearGradient(...)}` tường minh.

```ebi-demo-open
mut angle = 25deg
sig animated = LinearGradient(
    angle=angle,
    stops=[
        {offset=0, color=Color("blue3")},
        {offset=0.55, color=Color("purple3")},
        {offset=1, color=Color("orange3")},
    ],
)

<Box w-94% flex-row gap-10 justify-center items-center x_align={Align.Center} y_align={Align.Center}>
    <Box flex-1 h-112 rounded-xl bg-linear-to-br from-purple3 via-blue3 via-35% to-green3
        flex-col items-center justify-center>
        <Text text-sm font_weight={650}>Utilities</Text>
    </Box>
    <Box flex-1 h-112 rounded-xl fill={animated}
        flex-col items-center justify-center>
        <Text text-sm font_weight={650}>Animated stops</Text>
    </Box>
    <Box flex-1 h-112 rounded-xl bg-linear-to-r from-orange3
        flex-col items-center justify-center border border-dark2>
        <Text text-sm font_weight={650}>Fade out</Text>
    </Box>
</Box>

animate(angle, to=385deg, duration=3.2s, ease="linear")
```

```ebi-signature
LinearGradient(
    from?: Color,
    to?: Color,
    angle: Angle = 0deg,
    stops?: List<{offset: Number, color: Color}>
): LinearGradient
```

- Truyền hai điểm đầu cuối (`from` và `to`) hoặc một danh sách `stops` có thứ tự với `offset` trong `0..1` (không truyền cả hai). `0deg` hướng sang phải và tăng theo chiều kim đồng hồ (`90deg` hướng xuống dưới).
- Trên thẻ XML, kết hợp một tiện ích hướng (`bg-linear-to-{r,br,b,bl,l,tl,t,tr}` hoặc `bg-gradient-to-*`) với `from-COLOR`, `via-COLOR` tùy chọn và `to-COLOR` tùy chọn.
- Định vị các điểm dừng bằng `from-N%`, `via-N%` và `to-N%` (`from <= via <= to`). Bỏ qua `to-COLOR` sẽ mờ dần mượt mà sang bản sao trong suốt của điểm dừng liền trước. Không thể kết hợp tiện ích chuyển sắc với thuộc tính `fill=` tường minh trên cùng một thẻ.
