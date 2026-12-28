# Không gian làm việc

Tạo dự án, thiết lập kích thước khung vẽ và tốc độ khung hình, sau đó làm việc
trên bốn khung: Trình kiểm tra ở bên trái, Xem trước ở giữa, Biểu đồ đo (Scopes)
ở bên phải và Dòng thời gian ở phía dưới.

![Không gian làm việc Shrimply với menu Dòng thời gian ở bên trái thước thời gian và Bộ giám sát âm thanh ở bên phải](../img/editor-workspace-scopes.svg)

Trên máy tính, hãy chọn một tệp `.shrimplydb` mới cho mỗi dự án. Cơ sở dữ liệu này lưu trữ dòng thời gian, tệp dự án, tham chiếu phương tiện, các thao tác chỉnh sửa, nhánh và điểm kiểm tra. Hãy giữ lại phương tiện gốc. Đóng tất cả phiên làm việc trước khi sao chép cơ sở dữ liệu để các thao tác ghi đang chờ trong nhật ký của nó được ghi hoàn tất vào tệp dự án.

Mở **Cài đặt dự án → Lịch sử** để xem [biểu đồ nhánh](../servers/project-server.md#shared-projects-and-version-history). **Chuyển phiên bản** bắt đầu từ bất kỳ bản sửa đổi nào. Lần chỉnh sửa đầu tiên sẽ tạo một nhánh. **Đặt làm mặc định** thay đổi nhánh sẽ mở trong lần tiếp theo. Chọn **Tạo điểm kiểm tra…** trên bất kỳ bản sửa đổi nào để nhóm các chỉnh sửa kể từ điểm kiểm tra trước đó. Thêm một điểm kiểm tra sớm hơn sẽ tự động tách nhóm. **Thẻ** dự án giúp sắp xếp các dự án trong trình khởi chạy.

Sử dụng **Lưu thành…** để chọn định dạng. Tệp `.shrimplydb` mới mở một bản sao chứa tất cả các nhánh cục bộ, bản sửa đổi và điểm kiểm tra. Chọn tên tệp mới và giữ nguyên phương tiện gốc. Bản chụp dự án `.shrimp` chỉ chứa bản sửa đổi hiện tại và giữ bạn ở lại nhánh đang mở. Mở bản chụp dự án sẽ nhập một cơ sở dữ liệu mới và không làm thay đổi tệp gốc.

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

Ngăn **Biểu đồ đo** nằm ở bên phải trình phát. Chọn một thẻ ở trên cùng hoặc mở **…** để xem các thẻ không hiển thị hết. Kéo thanh chia ngăn để tạo thêm không gian cho các thẻ khác. Chọn một clip sẽ mở chế độ xem mặc định của nó trừ khi Bảng điều khiển đang hoạt động.

| Clip đang chọn | Thẻ mặc định | Các thẻ phân tích khác |
| --- | --- | --- |
| Clip video hoặc không chọn gì | Dạng sóng | Biểu đồ RGB Parade |
| Clip âm thanh | Phổ đồ | Phổ tần số, Dạng sóng Stereo, Dạng sóng, Biểu đồ RGB Parade |
| Clip Ebi | Phần tử | Dạng sóng, Biểu đồ RGB Parade |

Đối với clip Ebi, hãy chọn một phần tử trong cây hoặc dùng nút con trỏ để chọn phần tử đó trong khung Xem trước. Ngăn bên dưới hiển thị các thuộc tính của phần tử đã chọn.

**Bảng điều khiển** hiển thị các thông báo nhật ký gần đây từ trình chỉnh sửa đang chạy. Cuộn lên để tạm dừng cuộn tự động và quay lại cuối trang để theo dõi các thông báo mới. **Sao chép** sao chép lịch sử đang hiển thị. **Xóa** xóa lịch sử đó.

### Thước đo mức âm thanh trực tiếp

Nhấp chuột phải vào phần tiêu đề bên trái thước thời gian để mở menu Dòng thời
gian. Bật **Hiện màn hình giám sát âm thanh** để xem mức đỉnh âm thanh nổi tính
bằng dB ở cạnh phải của dòng thời gian.
