# Tập hợp

Danh sách và từ điển có tính bền vững (persistent) và chia sẻ vùng lưu trữ giữa các bản chụp:
mỗi thao tác chỉnh sửa đều trả về một giá trị mới trong khi các tham chiếu hiện có vẫn giữ nguyên
nội dung trước đó.

`value.len()` và `len(value)` có thể dùng thay thế cho nhau trên chuỗi, danh sách, mảng,
từ điển, đối tượng/mảng dữ liệu, DataFrame và series. Các thao tác tra cứu cũng dùng
cú pháp phương thức, chẳng hạn như `items.get(0)` và `data.keys()`.

## Độ dài danh sách trong kiểu

`List<T, N>` mô tả một danh sách gồm chính xác `N` phần tử. Bỏ qua `N` hoặc viết
`_` để không chỉ định độ dài:

```ebi
let values = [1, 2, 3]                 # List<Number, 3>
let triple: List<Number, 3> = values
let arbitrary: List<Number> = values
let also_arbitrary: List<Number, _> = values
type Pair<T> = List<T, 2>
```

Trình kiểm tra kiểu áp đặt các độ dài đã biết xuyên suốt phép gán, lời gọi hàm, giá trị trả về và
thao tác đọc có định kiểu. `map`, `scan`, `sort` và `reverse` giữ nguyên độ dài; `zip` lấy
độ dài nhỏ hơn; `concat` cộng gộp các độ dài.

## Các thao tác trên danh sách

Các phương thức danh sách trả về danh sách bất biến mới và chấp nhận các hàm gọi lại có tên, tổng quát, có điều kiện bảo vệ (guarded) hoặc
ẩn danh. Ví dụ: `[1, 2].append(3).len()` cho kết quả là `3`.

```ebi-demo
fn square(value: Number): Number { return value * value }
fn positive(value: Number): Bool { return value > 0 }
fn combine(total: Number, value: Number): Number { return total + value }

let values = [-2, 1, 3, 3]
let squares = values.map(square)
let positives = values.filter(positive)
let total = values.fold(0, combine)
let running = values.scan(0, combine)
let distinct = values.sort().unique()
let insertion = distinct.bisect_right(3)
{squares=squares, positives=positives, total=total, running=running,
 distinct=distinct, insertion=insertion}
```

| Phương thức | Hành vi |
| --- | --- |
| `append(v)` / `appendleft(v)` / `pop()` / `popleft()` | Thao tác thêm/bớt kiểu hàng đợi hai đầu (deque) ở cả hai đầu danh sách. |
| `get(index)` / `replace_at(index, value)` | Đọc an toàn (`Option`) hoặc thay thế phần tử bất biến. |
| `map(callback)` / `flat_map(callback)` | Biến đổi từng phần tử; `flat_map` nối phẳng các danh sách trả về. |
| `filter(callback)` | Giữ lại các phần tử mà hàm điều kiện trả về `true`. |
| `reduce(callback)` | Kết hợp từ phần tử đầu tiên (báo lỗi nếu danh sách rỗng). |
| `fold(initial, callback)` | Kết hợp bắt đầu từ một giá trị khởi tạo tường minh. |
| `scan(initial, callback)` | Trả về giá trị tích lũy sau mỗi phần tử (giữ nguyên độ dài). |
| `any` / `all` / `find` / `position` | Các hàm kiểm tra dừng sớm (`find` và `position` trả về `Option`). |
| `enumerate()` / `zip(other)` | Trả về các bản ghi `{index, value}` hoặc `{left, right}` (`zip` dừng ở danh sách ngắn hơn). |
| `take(count)` / `drop(count)` / `slice(start=..., end=..., step=...)` | Chọn danh sách con theo cùng quy tắc với cú pháp cắt lát. |
| `reverse()` | Đảo ngược thứ tự mà không làm thay đổi danh sách gốc. |
| `sort(key=..., reverse=false)` | Sắp xếp ổn định; hàm `key` vô hướng tùy chọn được tính một lần cho mỗi phần tử. |
| `unique(key=...)` | Giữ lại lần xuất hiện đầu tiên của mỗi khóa vô hướng theo thứ tự đầu vào. |
| `bisect_left(value, lo=..., hi=...)` | Chỉ số chèn đứng trước các khóa bằng nhau trong đầu vào đã sắp xếp tăng dần. |
| `bisect_right(value, lo=..., hi=...)` | Chỉ số chèn đứng sau các khóa bằng nhau trong đầu vào đã sắp xếp tăng dần. |

## Cắt lát và mảng

Dùng `items[start:end:step]` để cắt lát một danh sách hoặc `Array<T>`. Chỉ số kết thúc
không bao gồm phần tử tại đó, có thể lược bỏ bất kỳ cận nào, cận âm đếm ngược từ cuối và
bước âm sẽ duyệt lùi. Bước mặc định là `1` (bước bằng 0 sẽ báo lỗi).

```ebi
let items = [0, 1, 2, 3, 4]
let middle = items[1:4]      # [1, 2, 3]
let tail = items[-2:]        # [3, 4]
let every_other = items[::2] # [0, 2, 4]
let reversed = items[::-1]   # [4, 3, 2, 1]
```

Các lát cắt liên tiếp chia sẻ vùng lưu trữ của tập hợp. Đối với `Array<T>`, thao tác cắt lát hoạt động
dọc theo trục đầu tiên và giữ nguyên các chiều còn lại.

## Dict, Counter, ChainMap và OrderedDict

- **`Dict`** sử dụng khóa kiểu chuỗi. Dùng `with_key(key, value)` và
  `without_key(key)` để chỉnh sửa, `get(key)` cho các khóa có thể không tồn tại
  (`settings.get("theme").unwrap(Data("light"))`), và `decode<T>` để chuyển đổi
  `Data` phi cấu trúc thành giá trị có định kiểu:

```ebi-demo
let settings = {"presentation": {"title": "Daily readings"}}
decode<String>(settings["presentation"]["title"])
```

- **`Counter`** nhận một danh sách chuỗi, một chuỗi (đếm theo từng ký tự) hoặc
  một từ điển chứa số đếm có dấu. `Counter.count` trả về `0` cho các khóa không tồn tại;
  `Counter.update` và `Counter.subtract` trả về từ điển mới;
  `Counter.total` tính cả các số đếm âm; `Counter.elements` lặp lại các khóa
  có số đếm dương; `Counter.most_common` trả về các bản ghi `{key, count}`
  (khi bằng nhau sẽ giữ theo thứ tự khóa của từ điển):

```ebi-demo
let counts = Counter(["blue", "red", "blue", "green", "blue", "red"])
let updated = Counter.subtract(counts, ["red", "green"])
Counter.most_common(updated, 2)
```

- **`ChainMap`** tìm kiếm trong một danh sách từ điển từ đầu đến cuối
  (`ChainMap.get`, `ChainMap.flatten`). Dùng `appendleft` để thêm một
  lớp có độ ưu tiên cao hơn.
- **`OrderedDict`** giữ `keys` và `entries` theo thứ tự chèn, cùng với
  `OrderedDict.get`, `set`, `remove` và `move_to_end(last=false)` để đưa một
  khóa lên đầu.
