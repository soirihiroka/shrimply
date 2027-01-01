# Presenter

Bản xem trước Ebi trên web tự động mở các hoạt ảnh có thời lượng hữu hạn và điểm dừng `page()` dưới dạng bài trình chiếu. Dùng các mũi tên để chuyển trang và biểu tượng bốn góc để bật hoặc tắt chế độ toàn màn hình.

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

```ebi-scene
scenes/presenter.ebi
```

Từ CLI, kết xuất một điểm dừng đơn lẻ bằng `ebi render deck.ebi --page 1 --output slide.png`, hoặc xuất mọi trang trong một lượt bằng `ebi pages deck.ebi --output slides/`.
