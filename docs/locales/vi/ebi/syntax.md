# Cú pháp

## Câu lệnh, khối mã và chú thích

* Khối mã dùng dấu ngoặc nhọn `{ ... }`. Việc thụt lề chỉ mang tính thẩm mỹ.
* Kết thúc một câu lệnh bằng dấu chấm phẩy hoặc xuống dòng tại nơi mà token tiếp
  theo không thể nối tiếp câu lệnh đó. Một dòng mới bắt đầu bằng `(` hoặc `[` sẽ
  nối tiếp biểu thức gọi hàm hoặc truy cập chỉ mục; hãy dùng dấu chấm phẩy nếu
  bạn muốn bắt đầu một câu lệnh riêng biệt tại đó.
* Đặt giá trị trả về trên cùng dòng với `return`, hoặc mở dấu ngoặc đơn trên
  dòng đó cho giá trị nhiều dòng. Một câu lệnh `return` đứng riêng sẽ trả về
  `Unit`.
* Chú thích bắt đầu bằng `#` bên ngoài chuỗi ký tự và kéo dài đến hết dòng (màu
  hex phải được đặt trong dấu ngoặc kép: `Color("#3584e4")`). Các dòng `#` hoặc
  `##` liên tiếp ngay phía trên một hàm sẽ trở thành
  [tài liệu hàm](functions.md#function-documentation).
* Đối số có tên và giá trị bản ghi dùng dấu `=` (`wait(duration=1s)`,
  `{ field = value }`). Dấu hai chấm dùng để khai báo kiểu (`name: Type`) và
  phân tách các mục trong từ điển (`{"key": value}`).
* Trong chữ ký hàm, dấu `?` đánh dấu đối số tùy chọn (`name?: String`).
* `"home" / "user"` ghép các đoạn đường dẫn theo quy tắc đường dẫn của nền tảng
  máy chủ (`"home/user"` trên Unix, `home\user` trên Windows).

## Câu lệnh điều kiện

Sử dụng `if ready { ... }` hoặc `if (ready) { ... }`, và nối tiếp các nhánh bằng
`else if`. Sử dụng `ready ? 1 : 0` để chọn giá trị; chỉ nhánh được chọn mới thực
thi. Các biểu thức điều kiện lồng nhau như `a ? 1 : b ? 2 : 3` được nhóm thành
`a ? 1 : (b ? 2 : 3)`.

## Câu lệnh match

Sử dụng `match` để rẽ nhánh theo một chuỗi hoặc giá trị kiểu liệt kê (enum). Mỗi
`case` có một khối riêng và chỉ khối khớp đầu tiên được thực thi. Các biến thể
enum gắn kết dữ liệu đi kèm bằng `case Variant(binding) { ... }`. Dùng `case _`
ở cuối cùng cho mọi giá trị còn lại; với kiểu `String` không giới hạn, nhánh dự
phòng này là bắt buộc.

```ebi-demo
fn priority(status: String): Number {
    match status {
        case "urgent" { return 0 }
        case "normal" { return 1 }
        case _ { return 2 }
    }
}
priority("urgent")
```

## Vòng lặp và mô-đun

* `for item in collection { ... }` và `repeat count { ... }` chạy các vòng lặp
  chuẩn bị có giới hạn số lần lặp. Đệ quy bị từ chối.
* `import` phân giải mô-đun theo đường dẫn tương đối với mô-đun hiện tại và kiểm
  tra vòng phụ thuộc. Các mô-đun được nhập không bao giờ tự động phát hoạt ảnh.

## Cú pháp thẻ XML

Một thẻ XML gọi bất kỳ hàm nào — các [phần tử](elements.md) dựng sẵn hoặc các
[hàm](functions.md) do người dùng định nghĩa — bằng đối số có tên. Hàm có thể
trả về bất kỳ kiểu dữ liệu nào.

```ebi-demo
fn badge(numeric: Number, mode: "short" | "long", label: String, active: Bool): String {
    return "{label} {numeric} {mode} {active}"
}

<badge numeric-1 mode-short label="Take" active />
```

* Viết tên thuộc tính đứng riêng như `active` tương đương với truyền `true`; bỏ
  qua một đối số `Bool` sẽ truyền `false`. Dùng `active={expression}` cho giá
  trị được tính toán.
* Đối số dạng số có thể viết gọn thành `numeric-1`, `numeric--1` cho số âm, hoặc
  kèm đơn vị như `width-24pt`.
* Giá trị thuộc kiểu hợp chuỗi hằng có thể viết gọn như `mode-short`. Với kiểu
  `String` không giới hạn, hãy viết `label="Take"`.
* Các tiện ích định kiểu ánh xạ tới cùng tên tham số — ví dụ, `w-24` truyền đối
  số `width` tính theo đơn vị điểm (pt).

Nội dung lồng giữa cặp thẻ được truyền vào dưới dạng danh sách `children`. Văn
bản thuần trong danh sách phần tử sẽ trở thành phần tử `Text`; hãy bọc biểu thức
chuỗi trong dấu ngoặc nhọn (`{"hello"}`) nếu bạn muốn truyền trực tiếp giá trị
`String`. Các hàm tổng quát (generic) tự suy luận đối số kiểu từ đối số truyền
vào và `children`, hoặc nhận đối số kiểu tường minh ngay trên thẻ:

```ebi-demo
fn collect<T>(children: List<T>): List<T> { return children }
fn identity<T>(value: T): T { return value }

<collect>
    <identity<Number> value-3 />
    {4}
</collect>
```

Một hàm con nội tuyến có thể trả về một phần tử cố định có các thuộc tính hoạt
ảnh. Hãy truyền các giá trị đó dưới dạng tham số `sig` và sử dụng chúng trên các
thuộc tính của phần tử con.
