# Không gian làm việc

Tạo dự án, thiết lập kích thước khung vẽ và tốc độ khung hình, sau đó làm việc
trên bốn khung: Trình kiểm tra ở bên trái, Xem trước ở giữa, Biểu đồ đo (Scopes)
ở bên phải và Dòng thời gian ở phía dưới.

![Không gian làm việc Shrimply với menu Dòng thời gian ở bên trái thước thời gian và Bộ giám sát âm thanh ở bên phải](../img/editor-workspace-scopes.svg)

## Điều khiển thanh tiêu đề

- Bật hoặc tắt Trình kiểm tra bên trái (<kbd>Ctrl+1</kbd> / <kbd>⌘1</kbd>), Dòng
  thời gian bên dưới (<kbd>Ctrl+2</kbd> / <kbd>⌘2</kbd>) và khung Biểu đồ đo
  bên phải từ ba nút khung trên thanh tiêu đề.
- Nhấp vào tên dự án để đổi tên, biểu tượng thanh trượt để mở Cài đặt dự án (Cài
  đặt, Thông tin và Lịch sử), **Xuất** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) để
  kết xuất, hoặc biểu tượng menu để mở **Cài đặt** ứng dụng (<kbd>Ctrl+,</kbd> /
  <kbd>⌘,</kbd>) và **Phím tắt** (<kbd>Ctrl+?</kbd> / <kbd>⌘?</kbd>).

## Trình kiểm tra, Kho phương tiện và Nguồn

Khung bên trái sẽ thay đổi các tab cho phù hợp với lựa chọn hiện tại của bạn:

| Lựa chọn | Các tab hiển thị | Mục đích |
| --- | --- | --- |
| Không chọn gì | Kho phương tiện | Tìm kiếm tệp dự án, nhấp **+** (Nhập tệp… hoặc Tệp Ebi mới), kéo tài nguyên vào các rãnh và quản lý đồng bộ với [Máy chủ dự án](../servers/project-server.md). |
| Clip video hoặc âm thanh | Hiệu ứng, Nguồn | Điều chỉnh phát lại, biến đổi và [bộ hiệu chỉnh](effects.md) trong Hiệu ứng, hoặc tua phương tiện nguồn chưa cắt trên đồng hồ riêng trong Nguồn mà không di chuyển con trỏ phát của dòng thời gian. Nhấp Thông tin (ⓘ) để xem chi tiết luồng. |
| [Clip Ebi](media.md#ebi-clips) | Hiệu ứng, Nguồn (Nguồn / Xem trước) | Hiệu ứng hiển thị các đầu vào [`reflect(...)`](../ebi/variables.md#reflected-inputs) và kết nối Signals; Nguồn chuyển đổi giữa trình soạn thảo mã Ebi tích hợp và bản xem trước cảnh độc lập. |
| [Clip phụ đề](media.md#captions) | Văn bản, Hiệu ứng, Nguồn | Chỉnh sửa văn bản và hướng chữ trong Văn bản, hoặc bật ghi đè Bố cục và Giao diện trong Hiệu ứng. |
| [Chuyển cảnh](transitions.md) | Hiệu ứng, Nguồn | Chọn loại chuyển cảnh và đường cong trong Hiệu ứng, hoặc phát bản minh họa A/B trong Nguồn. |
| Rãnh hoặc Bình luận | Rãnh / Kiểm tra, hoặc Bình luận | Bật hoặc tắt rãnh, đặt ngôn ngữ cho rãnh phụ đề hoặc chỉnh sửa ghi chú dòng thời gian. |

## Thanh công cụ xem trước

Dọc theo cạnh trái của khung vẽ Xem trước:

- Nhấp vào số FPS trực tiếp để mở trình kiểm tra Hiệu năng (thời gian khung
  hình, Xóa và Sao chép JSON).
- Bật/tắt các đường gióng vùng an toàn và căn chỉnh (cuộn để thu phóng khung vẽ,
  kéo bằng nút giữa để di chuyển vùng nhìn, nhấp nút giữa để khớp khung).
- Khi [Máy chủ suy luận](../servers/compute-server.md) cung cấp OCR, hãy tạm
  dừng phát lại và nhấp Chọn văn bản để tô sáng và sao chép văn bản trực tiếp từ
  khung hình video đã kết xuất.
- Việc chọn một [clip vẽ](effects.md#paint-clips-and-tools) sẽ nối thêm các công
  cụ vẽ vector và lớp vỏ hành (onion-skin) vào cùng thanh này.

## Biểu đồ đo và Bộ giám sát âm thanh

Biểu đồ đo (Scopes) là khung phân tích bên phải, tách biệt với Trình kiểm tra.
Khi chọn tiêu điểm vào một clip, Biểu đồ đo tự động chuyển sang chế độ xem mặc
định cho loại clip đó, và menu phía trên cho phép bạn chọn chế độ khác bất kỳ
lúc nào:

| Clip đang chọn tiêu điểm | Chế độ mặc định | Các chế độ có trong danh sách thả xuống |
| --- | --- | --- |
| Clip video hoặc không chọn gì | Dạng sóng (Waveform) | Dạng sóng và RGB Parade (biểu đồ màu GPU trực tiếp của khung hình đã tổng hợp). |
| Clip âm thanh | Phổ đồ (Spectrogram) | Phổ đồ, Phổ tần số, Dạng sóng âm thanh nổi (Trái và Phải), Dạng sóng và RGB Parade. |
| Clip Ebi | Cây phần tử Ebi | Cây phần tử trực tiếp ở trên và các thuộc tính kiểu dáng/bố cục được tính toán ở dưới, kèm nút chọn phần tử trên khung vẽ (cùng Dạng sóng và RGB Parade). |

### Thước đo mức âm thanh trực tiếp

Nhấp chuột phải vào phần tiêu đề bên trái thước thời gian để mở menu Dòng thời
gian. Bật **Hiển thị bộ giám sát âm thanh** để xem mức đỉnh âm thanh nổi tính
bằng dB ở cạnh phải của dòng thời gian.
