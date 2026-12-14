# Kiểu dữ liệu

Các kiểu tích hợp sẵn bao gồm `Number`, `Bool`, `String`, `Color`, các đơn vị số học,
`Fraction`, `Element`, `Font`, `Random`, `Option<T>`, `List<T, N>`, `Array<T>`,
`Dict`, `Data`, `DataFrame`, `Curve`, `Texture`, bản ghi, enum và kiểu hợp hằng.

API chi tiết cho các kiểu phức hợp và kiểu chuyên biệt:

- [Tập hợp](types/collections.md) — `List<T, N>`, cắt lát, `Array<T>`, `Dict`, `Counter`, `ChainMap` và `OrderedDict`
- [DataFrame và SQL](types/dataframes-and-sql.md) — `DataFrame`, `Series` và truy vấn SQL định kiểu `query<T>`
- [Màu sắc](types/colors.md) — không gian màu, pha trộn, điều chỉnh theo cảm nhận thị giác và chuyển đổi
- [Đường cong](types/curves.md) — đường cong theo keyframe và đường dẫn hình học
- [Texture](types/textures.md) — khởi tạo `Texture`, bộ lọc, mặt nạ và ghép lớp

## Số, đơn vị và toán học chính xác

- **Số học chính xác:** số và thời gian sử dụng số học hữu tỉ có kiểm tra tràn số để
  dòng thời gian không bao giờ tích lũy sai số dấu phẩy động. `Fraction(num, den)` cung cấp
  `.numerator` và `.denominator`.
- **Thời lượng:** `0.5s`, `250ms`, `7m`, `4m1s`, `1s250ms` (các đơn vị ghép theo
  thứ tự giảm dần `m`, `s`, `ms`).
- **Bố cục và góc:** `pt`, `px` (`96px == 72pt`), `%`, `deg`. Các đơn vị không khớp nhau
  sẽ báo lỗi rõ ràng.
- **Vector và ma trận:** `List` chứa số hỗ trợ phép toán theo từng phần tử,
  `dot`, `norm`, `cross` và `concat(a, b)`. Danh sách lồng nhau theo thứ tự ưu tiên hàng
  (`List<List<Number, 3>, 2>`) hỗ trợ phép nhân ma trận `*`, `transpose` và `inverse`
  (tối đa 64×64).

### Ép kiểu và chuyển đổi vô hướng

Lời gọi hàm thử khớp kiểu chính xác trước, sau đó cho phép tối đa một lần ép kiểu vô hướng
được hỗ trợ cho mỗi đối số (ví dụ: truyền `"1.5"` cho tham số kiểu `Number`). Một chuỗi
không hợp lệ sẽ thất bại với lỗi chuyển đổi.

- `Duration` chuyển sang số giây chính xác khi truyền cho tham số kiểu `Number`,
  trả về từ biểu thức kiểu `Number`, hoặc dùng chung trong phép toán/so sánh như
  `2 + 500ms` hoặc `500ms < 1`. Nhân hoặc chia thời lượng với một số trả về
  `Duration`; chia hai thời lượng trả về một tỉ số không đơn vị.
- Một `Number` truyền cho tham số kiểu `Duration` được hiểu là số giây
  (`wait(0.5)` chờ `500ms`).
- Truyền `Number` hoặc `Duration` cho tham số kiểu `String` sẽ định dạng giá trị đó giống như
  `str(value)` (định dạng thời lượng mặc định dùng giây và mili-giây như
  `"1s500ms"`, hoặc phân số chính xác như `"1/3s"`). Khi hai nhánh khớp đòi hỏi
  cùng số lần ép kiểu, Ebi ưu tiên nhánh có ít chuyển đổi sang chuỗi hơn.

Các hàm khởi tạo và phân tích cú pháp tường minh:

- `float(value)` — phân tích chuỗi thập phân hoặc chuỗi thời lượng và chuyển đổi thời lượng sang
  giây.
- `int(value)` — phân tích chuỗi số nguyên hoặc chuỗi thời lượng, cắt phần thập phân về phía
  0 và chuyển giá trị boolean thành `0` hoặc `1`.
- `bool(value)` — chuyển đổi số bằng 0/khác 0 và chuỗi `"false"`/`"true"`.
- `Duration(value)` — chuyển đổi số giây hoặc phân tích chuỗi có kèm đơn vị như
  `"1s500ms"`.
- `try_int`, `try_float`, `try_bool`, `try_duration` — trả về `Option<T>` khi
  việc phân tích có thể thất bại.
- `str(value, format=...)` — định dạng bất kỳ giá trị nào thành văn bản.

## Chuỗi và định dạng

Chuỗi thông thường tự động nội suy biểu thức và đặc tả định dạng theo kiểu Python
mà không cần tiền tố `f`. Chuỗi thô `r"..."` giữ nguyên dấu ngoặc nhọn dưới dạng ký tự thường trong khi vẫn hỗ trợ
các chuỗi thoát chuẩn (`\n`, `\"`). Dùng cặp ngoặc nhọn kép để viết dấu ngoặc nhọn thật. Dấu nháy
ba lần (`"""..."""` / `'''...'''`) giữ nguyên văn bản nhiều dòng.

```ebi-demo
let num = 42
let binary = "bits={num:08b}"
let fraction = "share={0.125:.1%}"
let literal = r"{this is literal text}"
mut count = 1
sig caption = "count={count}"
count = 2
{binary=binary, fraction=fraction, literal=literal, caption=caption}
```

`str(value, format="08b")` dùng cùng bộ định dạng (`b`, `o`, `x`, `X`, `d`,
`c`, `f`, `F`, `e`, `E`, `g`, `G`, `%`, `conversion="s"|"r"|"a"`, căn lề,
ký tự đệm, dấu và độ chính xác; mã định dạng theo vùng `n` bị từ chối).

Các phương thức chuỗi hoạt động trên từng giá trị vô hướng Unicode: `len()` (hoặc `len(text)`),
`trim()`, `split(separator)` (ký tự tách không rỗng, giữ lại các phần rỗng),
`replace(from, to)` và `pad_start` / `pad_end` / `pad_center(width, fill?)`
(ký tự đệm gồm một ký tự, mặc định là khoảng trắng).

## Bản ghi, enum, option và kiểu hợp

Kiểu bản ghi có tính cấu trúc và kết hợp được với `&` và `-`:

```ebi
type RunInfo = { run: String, n: Number }
type Measurements = { x: Number, y: Number }
type Sample = RunInfo & Measurements
type Coordinates = Sample - RunInfo
```

- **Enum** hỗ trợ dữ liệu đi kèm (payload) và câu lệnh [`match`](syntax.md#match-statements) vét cạn mọi trường hợp.
- **`Option<T>`** biểu diễn một giá trị tùy chọn (`Some` / `None`). Dùng
  `option.unwrap(default)` để lấy giá trị hoặc dùng giá trị mặc định dự phòng.
- **Kiểu hợp chuỗi hằng** định nghĩa một tập đóng các lựa chọn và có thể đặt tên bằng
  `type`:

```ebi-demo
type Variant = "before" | "after"
fn select_variant(variant: Variant): Variant { return variant }
select_variant("before")
```

Thư viện chuẩn cung cấp `Easing` và `EditAnimation`, và bạn có thể định nghĩa
các bí danh hẹp hơn chẳng hạn như `type AnimationType = "type" | "morph"`.

## Giá trị ngẫu nhiên

`Random(seed=42)` tạo một nguồn ngẫu nhiên tất định (hạt giống mặc định là `0`).
Hạt giống và chỉ số mẫu đều là số nguyên 64-bit không âm. Mỗi phương thức nhận một
chỉ số mẫu tường minh, vì vậy lấy mẫu theo bất kỳ thứ tự nào cũng cho kết quả giống hệt nhau:

```ebi-demo
let rng = Random(seed = 42)
let x = rng.number(0, min = -40%, max = 40%)
let count = rng.integer(1, min = 1, max = 5)
let visible = rng.chance(2, probability = 0.75)
let direction = rng.choose(3, [-1, 1])
{x=x, count=count, visible=visible, direction=direction}
```

`number` và `integer` bao gồm `min` và không bao gồm `max`. Khi không có cận,
`number` lấy mẫu trong `[0, 1)`; truyền các cận có cùng đơn vị để lấy mẫu trực tiếp phần trăm,
thời lượng hoặc góc. `integer` yêu cầu đủ cả hai cận, `chance` nhận
xác suất trong `[0, 1]` và `choose` chọn một phần tử từ danh sách hoặc
mảng không rỗng.
