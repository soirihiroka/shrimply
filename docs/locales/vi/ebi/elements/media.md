# Hình ảnh và Video

Dùng `<Image>` để hiển thị ảnh bitmap, SVG, [Texture](../graphics/textures.md) thủ tục hoặc [shader pixel 2D](../graphics/shaders.md#2d-pixel-shaders), `<Video>` để xếp lớp các đoạn video trong cảnh và `<QrCode>` để kết xuất mã QR ISO/IEC 18004 có thể quét. Cả ba đều hỗ trợ cắt bo góc, các chế độ `fit` và [hiệu ứng pixel GPU `Effect`](../graphics/materials-and-effects.md#gpu-pixel-effects) theo từng lớp.

```ebi-demo-open
let flowers = "https://cdn.jsdelivr.net/gh/mdn/shared-assets@bce59dcddb61940e27bb690b1298b1b311a4a7cf/videos/flower.mp4"
let insect = "https://upload.wikimedia.org/wikipedia/commons/0/04/Bumblebee_on_flowers.webm"
let speed: Number<0.25, 3, 0.05> = reflect(1, label="Playback speed")
mut intro = 0.0
mut split = 0.0
mut expand = 0.0
mut outro = 0.0

fn monochrome(amount: Number, red: Number, green: Number, blue: Number): List<Effect> {
    let luma = [0.2126, 0.7152, 0.0722] * amount
    let color = 1.0 - amount
    return amount == 0.0 ? [] : [Effect.channel_mixer(red=[color, 0, 0] + red * luma,
        green=[0, color, 0] + green * luma, blue=[0, 0, color] + blue * luma)]
}

let left = <Video src={flowers} width={100% - 52% * split} height={100% - 18% * split}
    position={[-25% * split, 0%]} radius={18pt * split} opacity={intro * (1.0 - expand)}
    effects={monochrome(split, 0.98, 0.67, 0.36)} fit="cover" offset={500ms} rate={speed} loop={true}/>
let right = <Video src={insect} width={48% + 52% * expand} height={82% + 18% * expand}
    position={[(76% - 51% * split) * (1.0 - expand), 0%]} radius={18pt * (1.0 - expand)} opacity={1.0 - outro}
    effects={monochrome(1.0 - expand, 0.35, 0.85, 0.98)} fit="cover" rate={speed} loop={true}/>

left
animate(intro, to=1.0, duration=650ms, ease="smootherstep")
wait(450ms)
right
animate(split, to=1.0, duration=1.2s, ease="spring")
wait(900ms)
animate(expand, to=1.0, duration=1.3s, ease="spring")
wait(700ms)
animate(outro, to=1.0, duration=650ms, ease="smootherstep")
wait(300ms)
```

[Đoạn phim bông hoa từ MDN](https://github.com/mdn/shared-assets/tree/main/videos) và [đoạn phim ong nghệ của Роман Рябенко, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## Hình ảnh

Truyền một `Texture`, `ShaderTexture(...)`, đường dẫn tương đối so với tệp `.ebi`, hoặc một URL HTTPS vào `src`. `<Image>` chấp nhận mọi [định dạng bitmap được `Texture` giải mã](../graphics/textures.md#creating-and-loading-textures) cùng với tệp và URL SVG.

- Đặt `width` hoặc `height` để giữ nguyên tỷ lệ khung hình, hoặc đặt cả hai kèm `fit="cover"` để cắt căn giữa.
- Bo góc (`radius`, `rounded-lg`, `rounded-full`) cắt đều cho cả texture, ảnh bitmap và SVG.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

### Tạo hoạt ảnh cho một phần của SVG

Nhắm tới `id` của một phần tử hoặc nhóm SVG có thể vẽ (không có `#`) bằng `part="needle"` để chỉ kết xuất cây con đó và `exclude="needle"` để kết xuất toàn bộ phần còn lại. Cả hai lớp đều giữ nguyên viewBox, các phép biến đổi cha, mặt nạ và vùng cắt của SVG, đồng thời xoay quanh tâm khung ảnh (như trong [tệp SVG mặt đồng hồ này](../../img/ebi-dial.svg)):

```ebi-demo-open
let dial = "https://raw.githubusercontent.com/soirihiroka/shrimply/main/docs/source/img/ebi-dial.svg"
let hand = <Image src={dial} part="needle" width={180pt} rotation={-125deg}
    x_align={Align.Center} y_align={Align.Center}/>
<Image src={dial} exclude="needle" width={180pt} x_align={Align.Center} y_align={Align.Center}/>
hand.rotate_to(95deg, duration=1.6s, ease="smootherstep")
hand.rotate_to(35deg, duration=900ms)
wait(400ms)
hand.rotate_to(-125deg, duration=900ms, ease="smootherstep")
```

Mỗi `<Image>` chọn tối đa một `id` duy nhất trong cây vẽ chính (các ID bên trong `<defs>` hoặc ID bị thiếu/trùng lặp sẽ báo lỗi ở giai đoạn chuẩn bị).

## Video

Một lớp `<Video>` bắt đầu phát khi được gắn lên dòng thời gian:

- `offset` chọn mốc thời gian bắt đầu trong tệp phương tiện nguồn.
- `rate` điều chỉnh tốc độ phát (`1` là tốc độ bình thường, `0.5` là một nửa tốc độ).
- `loop=true` lặp lại liên tục; khi đặt `false`, khung hình cuối cùng sẽ được giữ nguyên.
- `<Video>` chỉ kết xuất khung hình hình ảnh; hãy đặt âm thanh nhạc nền trên một rãnh âm thanh trong Shrimply.
- Các đoạn phim từ xa trên trình duyệt yêu cầu URL HTTPS hỗ trợ tua (seekable) có bật CORS và công khai tiêu đề `Content-Range`.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

**Inochi2D**

Đặt tệp `.inp` hoặc `.inx` cục bộ bên cạnh tệp Ebi. Sử dụng chính xác tên tham số và nút vật lý từ giàn khung của bạn. Ví dụ sau xoay đầu, thả tất cả bộ điều khiển vật lý, sau đó khởi động lại chúng.

```ebi
let avatar = <Inochi2D src="Aka.inx" width={480pt} height={480pt}
    keys={[
        {at: 0s, name: "Head:: Yaw-Pitch", x: -0.7, y: 0},
        {at: 1s, name: "Head:: Yaw-Pitch", x: 0.7, y: 0}
    ]}
    switches={[
        {at: 800ms, node: "*", enabled: false},
        {at: 1500ms, node: "*", enabled: true}
    ]} />
Animation(children=[avatar])
wait(2s)
```

Thời gian tuân theo đồng hồ phát của phần tử. Giá trị sử dụng phạm vi tham số của giàn khung. Đặt `y` bằng 0 cho tham số một chiều. Mỗi rãnh nội suy tuyến tính từ giá trị mặc định và giữ nguyên khóa cuối cùng. Vật lý mặc định được bật trừ khi bạn đặt `physics={false}`. Thay `*` bằng tên bộ điều khiển để chỉ điều khiển riêng bộ đó. Công tắc áp dụng sau cùng sẽ có hiệu lực. Khi bị tắt, bộ điều khiển sẽ để trống tham số đích cho phép tạo hoạt ảnh trực tiếp.

Trình kết xuất hỗ trợ kết cấu PNG và TGA, các bộ phận, lớp tổng hợp, nhóm lưới và vật lý con lắc đơn giản. Nó vẽ lại lưới đã biến dạng ở kích thước đầu ra. Hoạt ảnh tích hợp trong mô hình và kết cấu BC7 không được hỗ trợ.

## Mã QR

Dùng `<QrCode>` để đặt trực tiếp một mã QR ISO/IEC 18004 sắc nét, có thể quét vào cảnh, hoặc [`Texture.qr_code`](../graphics/textures.md#creating-and-loading-textures) để tạo mã QR dưới dạng `Texture` dùng cho ghép lớp, bộ lọc hoặc vật liệu 3D.

```ebi-demo-open
mut hue = 220deg
sig accent = Oklch(0.32, 0.14, hue)
let qr = <QrCode data="https://shrimply.dev" ec="H" dark={accent} light="light1"
    width={148pt} rounded-lg x_align={Align.Center} y_align={Align.Center}/>

qr
animate(hue, to=340deg, duration=1.8s, ease="smootherstep")
animate(hue, to=220deg, duration=1.8s, ease="smootherstep")
```

```ebi-signature
QrCode(
    data: String,
    ec: "L" | "M" | "Q" | "H" = "M",
    quiet_zone: Number = 4,
    dark: Color = Color("#000000"),
    light: Color = Color("#ffffff"),
    module_size: Number = 1,
    version?: Number,
    mask?: Number,
    boost_ec: Bool = false,
    fit: "contain" | "fill" | "cover" = "contain"
): Element
```

| `ec` | Khả năng khôi phục | Ứng dụng điển hình |
| --- | --- | --- |
| `"L"` | ~7% | Biểu tượng nhỏ nhất khi độ tương phản in ấn hoặc hiển thị rõ ràng. |
| `"M"` | ~15% (mặc định) | Cân bằng đa dụng giữa mật độ và khả năng chịu lỗi. |
| `"Q"` | ~25% | Chịu nhiễu hoặc kích thước màn hình nhỏ tốt hơn. |
| `"H"` | ~30% | Độ dư thừa tối đa, hữu ích khi chèn huy hiệu hoặc logo ở giữa. |

- `quiet_zone` đặt độ rộng viền sáng theo số mô-đun (mặc định `4`, `0` để bỏ viền).
- `dark` và `light` chấp nhận mọi `Color` (hoặc chuỗi màu rút gọn như `dark="blue5"` và `light="transparent"` trong thẻ XML).
- `module_size` đặt kích thước theo pixel của mỗi mô-đun vuông (mặc định `1`, phóng to sắc nét nhờ lấy mẫu láng giềng gần nhất).
- Bỏ qua `version` (`1..40`) và `mask` (`0..7`) để tự động chọn kích thước tối thiểu và mặt nạ tối ưu; truyền `boost_ec=true` (hoặc viết gọn `boost_ec` trong thẻ) để tự động nâng mức sửa lỗi khi vẫn vừa trong phiên bản đã chọn.
- `fit` mặc định là `"contain"` để các mô-đun giữ đúng hình vuông trong khung không vuông.
- Mọi tùy chọn QR đều chấp nhận tín hiệu phản ứng và dùng chung bộ nhớ đệm `Texture.qr_code`.
