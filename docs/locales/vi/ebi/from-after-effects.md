# Chuyển từ After Effects

Biểu thức trong After Effects sử dụng JavaScript hoặc ExtendScript. Biểu thức
trong Shrimply sử dụng [Ebi](syntax.md). Các ví dụ dưới đây chuyển đổi những mẫu
phổ biến sang Ebi.

`value` là giá trị của thuộc tính trước khi chạy biểu thức. `t` là thời gian
chính xác của clip. Khi biểu thức cần một số thuần túy, Ebi sử dụng giá trị của
nó tính bằng giây. Xem [Biểu thức thuộc tính](expressions.md) để biết danh sách
đầu vào và hàm khả dụng.

## Chuyển động liên tục

Biểu thức này xoay 40 độ mỗi giây:

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
time * 40
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
t * 40
```

</figure>

</div>

## Biến

- `let` chụp lại giá trị tại thời điểm khai báo chạy. Dùng cho những giá trị bạn
  muốn giữ nguyên.
- `mut` tạo một biến mà bạn có thể gán lại giá trị.
- `sig` tạo một công thức động trong cảnh Ebi. Khi một giá trị mà nó phụ thuộc
  thay đổi, tín hiệu sẽ dùng giá trị mới. Biểu thức thuộc tính vốn đã chạy lại ở
  mỗi mẫu thời gian, nên hãy dùng `let` và `mut` trong biểu thức thuộc tính. Xem
  [Khai báo biến và tính phản ứng](variables.md#bindings-and-reactivity).

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
speed = 40;
speed = 20;
time * speed
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
let initial_speed = 40
mut speed = initial_speed
speed = 20
t * speed
```

</figure>

</div>

## Rung lắc (wiggle và shake)

`wiggle(frequency, amount)` dao động xung quanh giá trị hiện tại. Hãy nhân thời
gian tính bằng giây với tần số, nhân kết quả của `shake` với biên độ rồi cộng
vào giá trị hiện tại.

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
wiggle(5, 20)
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
value + shake(t * 5) * 20
```

</figure>

</div>

Với thuộc tính 2D, hãy cấp cho mỗi trục một hạt giống (seed) riêng:

```ebi
[
  x + shake(t * 5, 0) * 20,
  y + shake(t * 5, 1) * 20
]
```

## Dao động

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
value + Math.sin(time * 4) * 20
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
value + sin(t * 4) * 20
```

</figure>

</div>

## Ánh xạ lại giá trị

`lerp` kết hợp với giá trị tiến độ được kẹp giới hạn (`clamp`) thay thế cho
`linear`. Biểu thức này chạy từ 0 đến 100 trong hai giây:

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
linear(time, 0, 2, 0, 100)
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
lerp(0, 100, clamp(t / 2s, 0, 1))
```

</figure>

</div>

## Điều kiện

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
time < 1 ? 0 : 100
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
t < 1 ? 0 : 100
```

</figure>

</div>

## Những tính năng Shrimply không có

Shrimply không có `thisComp`, `thisLayer` hay liên kết tới thuộc tính khác. Biểu
thức không thể đọc các khung hình chính, do đó không có `loopIn()`, `loopOut()`
và `valueAtTime()`.

Để lặp lại một clip hỗ trợ chiến lược lặp, hãy mở **Tùy chọn → Lặp lại** trong
trình kiểm tra và đặt **Chiến lược** thành **Lặp lại** hoặc **Ping Pong**.
