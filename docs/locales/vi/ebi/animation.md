# Hoạt ảnh

Ebi sắp xếp các hoạt ảnh theo thời gian theo cách tương tự như [Box](layout.md) sắp xếp các phần tử trong không gian. Một `Animation` lập lịch cho các phần tử con của nó. Các thuộc tính `gap`, `padding` và `margin` của nó nhận thời lượng như `250ms`, trong khi các hình khối vẫn dùng điểm (pt) hoặc phần trăm cho vị trí của chúng.

```ebi-demo-open
fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} font_weight={650} fill="light1" position={[x, 37%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let rise = [0%, -44%]
let fall = [0%, 44%]

fn bob(item: Element, leg: Duration): Animation {
    return <Animation flow="sequence">
        {item.shift(rise, duration=leg, ease="smootherstep")}
        {item.shift(fall, duration=leg, ease="smootherstep")}
    </Animation>
}

fn square(x: Percent, color: Color): Element {
    return <Box w-32 h-32 rounded-6 fill={color} position={[x, 16%]}
        x_align={Align.Center} y_align={Align.Center} />
}

let blue = square(-33%, Color("blue3"))
let violet = square(-11%, Color("purple3"))
let orange = square(11%, Color("orange2"))
let green = square(33%, Color("green3"))

<Animation>
    {caption(-33%, "Parallel")}
    {caption(-11%, "Sequence")}
    {caption(11%, "Offset")}
    {caption(33%, "Repeat")}
    {blue}{violet}{orange}{green}
</Animation>

<Animation duration={3s}>
    <Animation flow="parallel">
        {bob(blue, 950ms)}
        {blue.rotate_to(180deg, duration=1.9s, ease="linear")}
    </Animation>
    <Animation flow="sequence" padding={150ms} gap={180ms}>
        {violet.shift(rise, duration=650ms, ease="smootherstep")}
        <Animation margin_start={150ms}>
            {violet.rotate_to(180deg, duration=650ms, ease="linear")}
        </Animation>
        {violet.shift(fall, duration=650ms, ease="smootherstep")}
    </Animation>
    <Animation position_mode="absolute" offset={750ms}>
        {bob(orange, 650ms)}
    </Animation>
    {bob(green, 350ms).repeat(4)}
</Animation>
```


## Luồng và khoảng cách

| Điều khiển | Tác dụng lên dòng thời gian |
| --- | --- |
| `flow="parallel"` | Các phần tử con chạy song song theo mặc định. Mỗi phần tử có thời lượng riêng. Một nhóm tự động định kích thước sẽ lấy khoảng thời gian dài nhất của các phần tử trong luồng cộng với `padding` của chính nó. |
| `flow="sequence"` | Các phần tử con phát lần lượt theo thứ tự. Các câu lệnh hoạt ảnh ở cấp cao nhất cũng phát theo thứ tự. |
| `gap` | Chèn khoảng nghỉ giữa các phần tử con liền kề trong một chuỗi tuần tự. |
| `stagger={150ms}` | Trong luồng song song, cộng thêm 150ms vào độ trễ bắt đầu của mỗi phần tử con kế tiếp. Các phần tử con định vị tuyệt đối giữ thời gian riêng và không tính vào độ trễ. |
| `padding`, `padding_start`, `padding_end` | Dành sẵn khoảng thời gian ở đầu và cuối một nhóm. `padding` đặt cho cả hai phía, và các thuộc tính riêng theo phía có thể ghi đè nó. |
| `margin`, `margin_start`, `margin_end` | Dành sẵn khoảng thời gian xung quanh một phần tử con trong luồng của nhóm cha. `margin` đặt cho cả hai phía. |
| `wait(500ms)` | Thêm một khoảng dừng tường minh dưới dạng phần tử con hoặc câu lệnh ở cấp cao nhất. |
| `wait_until("reveal", at=2s)` | Giữ cảnh hiện tại cho đến mốc hai giây tính từ đầu nguồn Ebi. |


### Đồng bộ với lời thoại

Gọi `wait_until` trực tiếp trong tập lệnh đầu vào, mỗi tên hằng duy nhất một lần. Một mốc (cue) phải nằm tại hoặc sau thời điểm hoạt ảnh trước kết thúc. Hành động tiếp theo bắt đầu tại mốc đó, nên việc sửa một khoảng dừng trước đó vẫn giữ các mốc sau ở đúng thời điểm đã chỉ định.

```ebi-scene
scenes/cues.ebi
```

Trong Shrimply, kéo một tên dọc theo cạnh dưới của clip Ebi để thay đổi thời điểm của nó cho clip đó. Điểm đánh dấu sẽ bám vào khung hình của dự án và nằm trong các khoảng dừng khả dụng. Thả ra để lưu thành một chỉnh sửa, hoặc hoàn tác để khôi phục thời điểm cũ. Tay nắm cắt clip được ưu tiên ở các mép. Nhãn xuất hiện trên lượt gốc ở cấp cao nhất. Bạn cũng có thể chỉnh thời điểm trong bảng kiểm tra, kể cả khi các nhãn nằm quá gần nhau để hiển thị. CLI chấp nhận ghi đè thời lượng như `--set cue.reveal='"3/2s"'`.

## Căn chỉnh hoạt ảnh trong thời lượng cố định

Đặt `duration` cho một nhóm để gán cho nó một khung thời gian cố định. Dùng `justify` để phân bổ khoảng thời gian dư bên trong khung thời gian đó, sau khi đã trừ phần đệm (`padding`), khoảng cách (`gap`) và lề (`margin`). Mỗi hình vuông dưới đây đều có cùng chuyển động đi lên, hạ xuống và cùng khung thời gian ba giây.

```ebi-demo-open
type Alignment = "start" | "center" | "end" | "between" | "around" | "evenly"

fn compare(x: Percent, mode: Alignment): Animation {
    let tile = <Box w-22 h-22 rounded-5 bg-blue3 position={[x, 20%]}
        x_align={Align.Center} y_align={Align.Center} />
    return <Animation>
        <Text font_size={10pt} fill="light1" position={[x, 39%]}
            x_align={Align.Center} y_align={Align.Center}>{mode}</Text>
        {tile}
        <Animation flow="sequence" duration={3s} justify={mode}>
            {tile.shift([0%, -50%], duration=550ms, ease="smootherstep")}
            {tile.shift([0%, 50%], duration=550ms, ease="smootherstep")}
        </Animation>
    </Animation>
}

<Animation>
    {compare(-40%, "start")}
    {compare(-24%, "center")}
    {compare(-8%, "end")}
    {compare(8%, "between")}
    {compare(24%, "around")}
    {compare(40%, "evenly")}
</Animation>
```

- `start`, `center` và `end` đặt toàn bộ chuỗi như một khối liền nhau. Trong luồng song song, `center` và `end` căn chỉnh từng phần tử con riêng lẻ theo khung thời gian.
- `between` dồn toàn bộ thời gian dư vào giữa các chuyển động, nên hình vuông đó ở vị trí trên cùng lâu nhất.
- `around` chia cho hai đầu mép ngoài một nửa lượng thời gian dư so với khoảng giữa các chuyển động. `evenly` chia đều thời gian dư cho mọi khoảng trống.

## Định kích thước, dịch chuyển và cắt xén một nhóm

| Điều khiển | Tác dụng lên dòng thời gian |
| --- | --- |
| `duration="auto"` | Mặc định. Đo theo các phần tử con nằm trong luồng của nhóm. |
| `duration="match_parent"` | Dùng thời lượng nội dung của nhóm cha bị ràng buộc sau khi trừ phần đệm của cha và lề của con. Cần đặt cho nhóm cha một thời lượng cố định hoặc thời lượng được xác định từ cha của nó. |
| `offset` | Dịch thời điểm bắt đầu của một phần tử con sớm hơn hoặc muộn hơn so với lịch. Một phần tử con ở chế độ tương đối vẫn giữ nguyên vị trí ban đầu của nó trong chuỗi. |
| `position_mode="absolute"` | Đặt một phần tử con tính từ điểm bắt đầu nội dung của nhóm cha, cộng với `offset` và lề đầu của nó. Phần tử này không chiếm thời lượng nào trong luồng của nhóm cha. |
| `overflow="hidden"` | Mặc định. Cắt xén hành động của phần tử con trong khung thời gian của nhóm. Một chuyển động bị cắt sẽ giữ nguyên giá trị đạt được tại ranh giới. |
| `overflow="visible"` | Cho phép phần tử con tiếp tục chạy vượt ra ngoài khung thời gian của nhóm, miễn vẫn nằm trong các giới hạn thời gian bao ngoài. |


```ebi-demo-open
fn marker(x: Percent, color: Color): Element {
    return <Box w-30 h-30 rounded-6 fill={color} position={[x, 18%]}
        x_align={Align.Center} y_align={Align.Center} />
}

fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} fill="light1" position={[x, 39%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let blue = marker(-33%, Color("blue3"))
let purple = marker(-11%, Color("purple3"))
let orange = marker(11%, Color("orange2"))
let green = marker(33%, Color("green3"))
let rise = [0%, -46%]
let fall = [0%, 46%]

fn round_trip(item: Element, clipping: "hidden" | "visible"): Animation {
    return <Animation flow="sequence" duration={1.5s} overflow={clipping}>
        {item.shift(rise, duration=1s, ease="linear")}
        {item.shift(fall, duration=1s, ease="linear")}
    </Animation>
}

<Animation>
    {caption(-33%, "Fill time")}
    {caption(-11%, "Start early")}
    {caption(11%, "Clip")}
    {caption(33%, "Overflow")}
    {blue}{purple}{orange}{green}
</Animation>

<Animation duration={3s} padding={250ms}>
    <Animation duration="match_parent" target={blue}>
        <MoveTo to={Curve(points=[[-33%, 18%], [-33%, -28%], [-33%, 18%]])}
            duration="match_parent" ease="linear" />
    </Animation>
    <Animation flow="sequence" padding_start={250ms} gap={150ms}>
        <Animation offset={-250ms}>
            {purple.shift(rise, duration=750ms, ease="linear")}
        </Animation>
        {purple.shift(fall, duration=750ms, ease="linear")}
    </Animation>
    {round_trip(orange, "hidden")}
    {round_trip(green, "visible")}
</Animation>
```

## Tái sử dụng và lặp lại kế hoạch hoạt ảnh

Gán một `Animation` cho biến hoặc trả về từ hàm, sau đó đặt nó vào nơi bạn muốn phát. Hàm `bob` trong ví dụ trả về một chuỗi tuần tự. `bob(green, 350ms).repeat(4)` phát chuỗi đó bốn lần song song với các đối tượng khác. Dùng `.repeat(forever)` cho một chu kỳ hữu hạn dương lặp lại liên tục. Một khung thời gian cố định bao ngoài có thể cắt xén vòng lặp vô hạn. Dùng `wait(forever)` để giữ nguyên khung hình hiện tại vô thời hạn.

## Các phương thức hoạt ảnh

Gọi các phương thức này trên một phần tử hoặc một danh sách phần tử. Một hành động sẽ hiển thị đối tượng mục tiêu của nó khi bắt đầu. Để hiển thị phần tử sớm hơn, hãy đặt tên biến hoặc thẻ XML của nó trực tiếp trong kịch bản hoặc làm phần tử con của một `Animation`. Thiết lập `duration` và `ease` khi cần. Thời lượng mặc định là `300ms`. Chuyển động mặc định dùng `"spring"`, còn làm mờ, tô màu và hiệu ứng hiện ra mặc định dùng `"smootherstep"`.

| Phương thức | Hiệu ứng |
| --- | --- |
| `move_to([x, y])`, `shift([dx, dy])` | Đặt vị trí tuyệt đối hoặc cộng thêm độ dịch chuyển. Dùng đơn vị chiều dài hoặc phần trăm. |
| `rotate_to(angle)`, `scale_to(number)` | Xoay hoặc thu phóng. Một `Box` xoay quanh tâm hình chữ nhật bố cục đã được tính toán của nó. |
| `transform_to(to)` | Biến đổi một hình thành hình đích trong khi giữ nguyên danh tính của đối tượng nhận. |
| `transform_from_copy(from)` | Tạo hoạt ảnh cho đối tượng nhận từ bản sao của nguồn và giữ nguyên nguồn tại chỗ. |
| `fill_to(color)` | Thay đổi màu tô. |
| `fade_in()`, `fade_out()` | Tạo hoạt ảnh độ mờ đục. |
| `create()`, `uncreate()` | Vẽ ra hoặc xóa đi đường nét vectơ. |
| `write()`, `unwrite()` | Viết theo nét rồi tô màu, hoặc xóa bỏ đường nét. |
| `grow_from_center()`, `shrink_to_center()` | Thu phóng một phần tử có kích thước cố định, căn giữa và không xoay. |
| `expand_x(origin=50%)`, `stretch_x_to(number, origin=50%)` | Hiện dần hoặc kéo giãn theo chiều ngang từ một điểm gốc. |
| `ripple(origin=[0.5, 0.5], tint=..., grain=1)` | Phát sóng nhấn thoáng qua trên một `Box` (`[0, 0]` góc trên bên trái đến `[1, 1]` góc dưới bên phải; thời lượng mặc định `825ms`). |

Dùng `animate(input, to=value, duration=1s)` để thay đổi một [biến khả biến](variables.md). Truyền `curve=` để tạo hoạt ảnh đi qua các [khung hình chính](types/curves.md).

### Thẻ XML hoạt ảnh

Mỗi phương thức hoạt ảnh phần tử cũng có một thẻ viết hoa chữ cái đầu tương ứng (như `<MoveTo>`, `<Shift>`, `<RotateTo>`, `<ScaleTo>`, `<FadeIn>`, `<FadeOut>`, `<FillTo>`, `<Create>`, `<Write>`, `<TransformTo>` và `<Ripple>`) kế thừa `target={element}` từ nhóm `<Animation target={...}>` bao ngoài (như ví dụ `duration="match_parent"` ở trên).

### Biến hình khối

```ebi-scene
scenes/transform.ebi
```


Truyền các danh sách có cùng kích thước để biến đổi nhiều hình cùng lúc. Việc ghép cặp tuân theo thứ tự danh sách. Với `match_shapes=true`, các hình học cục bộ giống hệt nhau được ghép cặp trước, bỏ qua vị trí, góc xoay, tỷ lệ và màu sắc; các hình còn lại được ghép theo thứ tự.

Sử dụng các phần tử `Path` tĩnh hoặc các phần tử `Box` rỗng có kích thước cố định và tô màu đặc. Ghép nét mở với nét mở, nét khép kín với nét khép kín và hình có tô màu với hình có tô màu. Dùng cùng tọa độ cha, căn chỉnh, kiểu nét, viền, hiệu ứng, kéo giãn và hiển thị cho mỗi cặp. Với đường dẫn căn giữa, đặt cả hai căn chỉnh của Box thành `Align.Center`. Giữ phần đệm, cắt xén và vật liệu trên một Box bao ngoài. Phép biến hình điều khiển đồng thời hình dạng, vị trí, góc xoay, tỷ lệ, màu tô và độ mờ.

## Kiểm tra trực quan

Dùng `assert(inside_canvas(card), at=1s)` để phát hiện phần tử nằm ngoài khung hình. Các quan hệ khác bao gồm `above`, `below`, `left_of`, `right_of`, `contains`, `overlaps`, `disjoint` và `touches`. Ví dụ, `always(one.above(two))` kiểm tra điều kiện trên toàn bộ hoạt ảnh.
