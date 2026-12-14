# Hình ảnh và Video

Dùng `<Image>` để hiển thị ảnh bitmap, SVG hoặc
[Kết cấu](../types/textures.md) tạo bằng thuật toán, và dùng `<Video>` để xếp lớp các đoạn video trong một
cảnh. Cả hai đều hỗ trợ cắt bo góc, các chế độ `fit` và các `Effect` GPU theo từng lớp.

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

[Đoạn phim hoa từ MDN](https://github.com/mdn/shared-assets/tree/main/videos) và [đoạn phim ong nghệ của Роман Рябенко, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## Hình ảnh

Truyền một `Texture`, đường dẫn ảnh cục bộ hoặc URL HTTPS vào `src`. `<Image>`
hỗ trợ tất cả [các định dạng bitmap được `Texture` giải mã](../types/textures.md#creating-and-loading-textures)
cũng như đường dẫn và URL SVG.

- Đặt một chiều (`width` hoặc `height`) để giữ nguyên tỷ lệ khung hình, hoặc đặt cả hai
  kèm `fit="cover"` để cắt cúp căn giữa.
- Bo góc (`radius`, `rounded-lg`, `rounded-full`) sẽ cắt trực tiếp lên chính hình ảnh,
  bao gồm cả kết cấu và SVG.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

Để xử lý pixel trực tiếp trước khi hiển thị, hãy tải hoặc tạo một
[Texture](../types/textures.md), hoặc kết xuất kết cấu thủ tục bằng một
[hàm GPU](../functions.md#gpu-functions).

## Video

Một đoạn `<Video>` bắt đầu phát ngay khi lớp của nó xuất hiện.

- `offset` chọn mốc thời gian bắt đầu trong tệp nguồn.
- `rate` điều chỉnh tốc độ phát (`1` là tốc độ bình thường, `0.5` là một nửa tốc độ).
- `loop=true` phát lặp lại đoạn phim; khi tắt lặp lại, khung hình cuối cùng sẽ được giữ nguyên
  trong phần thời lượng còn lại của lớp.
- `Video` chỉ kết xuất khung hình video — hãy thêm âm thanh riêng trong Shrimply.
- Dùng đường dẫn tương đối so với tệp `.ebi` cho các đoạn phim cục bộ. Đoạn phim từ xa trên
  trình duyệt yêu cầu URL HTTPS hỗ trợ tua (seekable) có bật CORS và công khai tiêu đề
  `Content-Range`.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

## Hiệu ứng GPU

`effects` chạy một danh sách các hiệu ứng pixel GPU theo đúng thứ tự sau khi kết xuất `Image`,
`Video` hoặc `Box` dùng `Material`. Hãy áp dụng hiệu ứng pixel cho toàn bộ lớp
[`Scene3D`](scene-3d.md) để bảo toàn thứ tự chiều sâu.

```ebi
mut exposure = 0
<Image src={texture} width={60%}
    effects={[Effect.color_correction(exposure=exposure, saturation=0.8), Effect.posterize(levels=12)]}/>
animate(exposure, to=1, duration=1.4s, ease="smootherstep")
```

Các hiệu ứng có sẵn bao gồm `Effect.color_correction` (`exposure` tính theo stop, `hue`
là một góc, `gamma`/`saturation`/`value` mặc định bằng `1`), `invert`,
`posterize`, `duotone`, `threshold` và `channel_mixer`.
