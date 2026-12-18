# Ebi Presenter

Trong bản xem trước Ebi trên web, chọn **Present** để bắt đầu bài trình chiếu có thời lượng hữu hạn. Chọn **Fullscreen** để hiển thị toàn màn hình và **Done** để quay về dòng thời gian.

* Quá trình phát bắt đầu ngay khi mở và tạm dừng ở điểm dừng `page()` đầu tiên.
* Nhấn <kbd>Right</kbd>, <kbd>Page Down</kbd> hoặc <kbd>Space</kbd> để chuyển
  sang điểm dừng tiếp theo.
* Nhấn <kbd>Left</kbd> hoặc <kbd>Page Up</kbd> để quay lại điểm dừng trước đó
  (hoặc trở về điểm dừng gần nhất vừa đạt tới trong lúc đang chuyển cảnh).
* Nhấn <kbd>F11</kbd> để bật/tắt toàn màn hình; nhấn <kbd>Escape</kbd> để thoát
  toàn màn hình.

Đặt `page()` trong chuỗi hoạt ảnh ngoài cùng tại mọi vị trí cần tạm dừng khi
trình chiếu. Trình chiếu cũng dừng lại ở cuối bất kỳ hoạt ảnh nào nằm sau lệnh
`page()` cuối cùng. Quá trình kết xuất Ebi thông thường xem `page()` có thời
lượng bằng 0. Hãy dùng `wait(duration)` để giữ hình theo thời gian định sẵn.
Các lớp vẫn tồn tại xuyên suốt các trang, vì vậy hãy ẩn hoặc tạo hoạt ảnh đưa
các phần tử cũ ra ngoài khi chuyển trang.

```ebi-demo-open
let first = <Text font_size={64pt}>First page</Text>
first
page()
first.shift([-120%, 0%], duration=0s)
let second = <Text font_size={64pt}>Second page</Text>
second
page()
second.shift([-120%, 0%], duration=300ms)
let third = <Text font_size={64pt}>Third page</Text>
third
page()
```
