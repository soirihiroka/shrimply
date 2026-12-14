# Đường cong

```ebi-demo-open
let route = Curve(keys=[
    Keyframe(time=0s, value=-138pt, interpolation="linear"),
    Keyframe(time=1s, value=0pt),
    Keyframe(time=2s, value=138pt),
    Keyframe(time=3s, value=-138pt)
])
mut position_x = -138pt
let track = <Box w-300 h-4 rounded-full bg-dark3 x_align={Align.Center} y_align={Align.Center}/>
let marker = <Box w-34 h-34 rounded-full fill="green3" position={[position_x,0pt]} x_align={Align.Center} y_align={Align.Center}/>
track
marker
animate(position_x, curve=route)
```

Hãy đổi kiểu nội suy của keyframe đầu tiên sang `"hold"`. Chấm tròn sẽ đứng yên ở vị trí ban đầu cho tới keyframe tiếp theo. `"linear"` di chuyển với tốc độ đều, còn `"bezier"` chuyển động mượt qua các keyframe.

## Giá trị theo keyframe

Một `Curve<T>` ánh xạ thời gian sang một giá trị số vô hướng hoặc một `List` số có kích thước cố định.

```ebi-signature
curve.sample(time: Duration): T
curve.at(progress: Number): T
curve.duration(): Duration
```

`sample` dùng mốc thời gian chính xác; `at` dùng tiến độ chuẩn hóa 0..1.
Các giá trị nằm ngoài khoảng keyframe sẽ giữ giá trị tại điểm đầu mút gần nhất. Thời gian âm sẽ báo lỗi.

`animate` nhận `to=` kèm thời lượng hoặc nhận `curve=`. Với đường cong,
thời lượng mặc định là mốc thời gian cuối cùng của nó; truyền thời lượng tường minh sẽ điều chỉnh lại thời gian của đường cong.
Không thể kết hợp `ease` với `curve`.

## Đối số của Keyframe

`Keyframe(time: Duration, value: T, ...)` trả về một bản ghi được dùng trong
`Curve(keys=[...])`. Tất cả các keyframe phải có cùng đơn vị và độ dài `List` khớp nhau.

| Đối số | Kiểu / mặc định | Ý nghĩa |
| --- | --- | --- |
| `time` | `Duration`; bắt buộc | Mốc thời gian; keyframe đầu tiên bằng 0, các mốc sau tăng nghiêm ngặt. |
| `value` | Số vô hướng hoặc `List` số có kích thước cố định; bắt buộc | Giá trị tại keyframe. |
| `interpolation` | `"bezier"` (mặc định), `"linear"`, `"hold"` | Cách keyframe này nối tới keyframe kế tiếp. |
| `tangents` | `"auto_clamped"` (mặc định), `"auto"`, `"manual"` | Tay nắm tự động có/không giới hạn vượt ngưỡng, hoặc tay nắm thủ công. |
| `handle_in` / `handle_out` | Tùy chọn `{time: Duration, value: T}` | Độ lệch tính từ keyframe này; thời gian vào không dương, thời gian ra không âm. |

Hãy reflect danh sách keyframe để chỉnh sửa trực tiếp trong Shrimply. Đường cong cho phép từ 2–4096 keyframe, tối đa
256 kênh và 65.536 thành phần keyframe/kênh; thời lượng hữu hạn tối đa là hai
giờ. Các tay nắm phải giữ đúng thứ tự trong từng đoạn.

## Đường dẫn hình học

`Curve(points=[[0,0], [10,20], [30,20]])` định nghĩa một đường dẫn không gắn với đồng hồ thời gian.
`at(progress)` lấy mẫu theo khoảng cách dọc đường dẫn; `direction(progress)` trả về
vector tiếp tuyến của nó. Hãy tạo hoạt ảnh cho một giá trị tiến độ vô hướng để điều khiển tốc độ di chuyển. Các thao tác gắn thời gian như
`sample`, `duration` và `animate(curve=...)` yêu cầu phải có keyframe.

Truyền một đường dẫn 2D làm đích của `move_to`. Điểm đầu và điểm cuối của nó đặt
vị trí bắt đầu và kết thúc của phần tử. Dùng hai tọa độ `pt` hoặc hai giá trị phần trăm
tại mỗi điểm, thống nhất cùng một đơn vị xuyên suốt.

```ebi
let arc = Curve(points=[[-120pt, 80pt], [0pt, -75pt], [120pt, 80pt]])
marker.move_to(arc, duration=800ms)
```

Đường dẫn hình học mặc định dùng nhịp thời gian tuyến tính và chấp nhận `ease=`. Đường dẫn theo keyframe
sử dụng các mốc thời gian và tay nắm easing của chính nó. Đặt `duration=` để điều chỉnh lại thời lượng của chúng.
