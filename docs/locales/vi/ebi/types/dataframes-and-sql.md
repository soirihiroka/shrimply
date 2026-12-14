# DataFrame và SQL

Ebi cho phép bạn biến đổi các danh sách bản ghi có định kiểu bằng các thao tác theo cột của `DataFrame`
hoặc SQL nhúng thông qua `query<T>`. Cả hai đều tạo ra dữ liệu có định kiểu sẵn sàng dùng cho
[Biểu đồ](../elements/charts.md).

## DataFrame

```ebi-demo
type Shot = { name: String, frames: Number }
let shots: List<Shot> = [
    {name="Wide shot", frames=120},
    {name="Cutaway", frames=36},
    {name="Close-up", frames=72},
    {name="End card", frames=48}
]
let frame = DataFrame(shots)
let minimum_frames = reflect(48)
frame[frame["frames"] >= minimum_frames].sort_values("frames", ascending=false)
```

Thay đổi **Minimum Frames** để điều chỉnh ngưỡng lọc. Gọi `.to_list()` khi bạn cần lấy lại
các hàng hoặc một cột dưới dạng `List` có định kiểu.

### Thao tác theo hàng và cột

| Thao tác | Mục đích |
| --- | --- |
| `df["value"]` | Trích xuất một cột có định kiểu (`Series`). |
| `df.select(["x", "y"])` | Giữ lại các cột chỉ định. |
| `df[df["value"] > 0]` | Lọc hàng bằng mặt nạ boolean tạo từ `df`. |
| `df.assign(ratio=df["x"] / df["y"])` | Thêm mới hoặc thay thế một cột. |
| `df.sort_values("value", ascending=false)` | Sắp xếp các hàng. |
| `df.head(5)`, `df.tail(5)` | Lấy các hàng đầu tiên hoặc cuối cùng. |
| `df.groupby("category").agg({value="sum"})` | Tổng hợp hàng theo từng nhóm. |
| `df.merge(other, on="id", how="left")` | Ghép nối các khung dữ liệu theo một cột khóa. |
| `df["value"].mean()`, `.sum()`, `.count()`, `.min()`, `.max()` | Tóm tắt thống kê một cột. |
| `df["value"].isna()`, `.fillna(0)` | Phát hiện hoặc thay thế các giá trị bị thiếu. |
| `df.dropna(subset=["value"])` | Loại bỏ các hàng có giá trị bị thiếu ở các cột đã chọn. |

Mỗi thao tác đều trả về một `DataFrame` bất biến mới. Tên cột phải là
chuỗi hằng và mặt nạ boolean phải xuất phát từ chính khung dữ liệu đang được lọc.

## Truy vấn SQL

Dùng `query<T>` để chạy truy vấn SQL trên một hoặc nhiều danh sách bản ghi có định kiểu và nhận
về một `List<T>` đã kiểm tra kiểu:

```ebi-demo
type Caption = { speaker: String, words: Number }
let captions: List<Caption> = [
    {speaker="Narrator", words=8},
    {speaker="Guest", words=15},
    {speaker="Host", words=23}
]
let minimum_words = reflect(10)
query<Caption>(
    "SELECT speaker, words FROM captions WHERE words >= {minimum_words} ORDER BY words",
    tables={captions=captions},
)
```

Thay đổi **Minimum Words** để lọc các hàng kết quả. Dùng `{value}` bên trong
chuỗi SQL để gắn tham số an toàn, hoặc `SqlIdent(name)` để đặt dấu trích dẫn cho một định danh
động. `query<Caption>` kiểm tra để đảm bảo các cột trả về khớp với
`Caption`. Dùng `Option<T>` cho các cột có thể rỗng và dùng `ORDER BY` bất cứ khi nào thứ tự
hàng quan trọng.
