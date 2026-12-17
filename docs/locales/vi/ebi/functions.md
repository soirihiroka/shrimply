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
hoặc truyền vào [Shader GPU](graphics/shaders.md).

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
