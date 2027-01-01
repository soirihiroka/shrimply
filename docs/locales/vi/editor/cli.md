# CLI

Trên máy tính để bàn, chọn **Cài đặt** trong **Cài đặt → Tích hợp → Dòng lệnh** để thêm `shrimply` và `ebi` vào `PATH` của bạn (hãy mở lại terminal sau đó). Liên kết `ebi` chạy [Ebi CLI](../ebi/cli.md) thông qua cùng tệp thực thi đó.

## Tìm lệnh

```console
$ shrimply --help
$ shrimply cli search "trim a clip"
$ shrimply clips trim --help
$ shrimply schema clips trim
```

Dùng `--project PATH` để chọn dự án và `--dry-run` để xem trước các chỉnh sửa được hỗ trợ.

## Dự án và phiên đang hoạt động

```console
$ shrimply project list --server http://localhost:27486 --query "Demo"
$ shrimply project sessions list
```

Cả hai lệnh đều trả về một `target` mà bạn có thể truyền vào `--project` hoặc đặt qua `SHRIMPLY_PROJECT` (đường dẫn `.shrimplydb` cục bộ hoặc `SERVER_URL#PROJECT_UUID`). Đặt `SHRIMPLY_CLIP` thành UUID của clip từ `clips list` để tránh phải lặp lại clip đích. Các cờ tường minh sẽ ghi đè giá trị mặc định của môi trường.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

Đối với dự án mới trên máy tính, hãy chọn một đường dẫn cơ sở dữ liệu chưa được sử dụng. Mở một bản chụp dự án `.shrimp` hiện có để nhập bản sao mới. Bỏ qua `--destination` để dùng tên tệp chưa sử dụng nằm cạnh bản chụp dự án.

```console
$ shrimply --project demo.shrimplydb project create --name Demo
$ shrimply --project demo.shrimplydb project export --destination demo.shrimp
$ shrimply --project demo.shrimp project open --destination review.shrimplydb
$ shrimply --project review.shrimplydb project history list --grouped
$ shrimply --project review.shrimplydb project history checkout --revision 0
```

Sử dụng `target` trả về làm đối số `--project` tiếp theo để chỉnh sửa bản chuyển sang đó. Đường dẫn cơ sở dữ liệu thuần túy sẽ theo nhánh mặc định. Dự án cục bộ và dự án chia sẻ sử dụng cùng các [lệnh lịch sử](../servers/project-server.md#cli-version-history).

## Kết xuất dự án

Kết xuất dự án `.shrimplydb` mà không cần mở trình chỉnh sửa (nếu có phiên đang hoạt động, quá trình kết xuất sẽ sử dụng bản chụp hiện tại của phiên đó):

```console
$ shrimply render --project project.shrimplydb -o video.mp4
$ shrimply render --help
```

Nhập [dòng thời gian bên ngoài](interchange.md) và lưu chúng dưới dạng `.shrimplydb` trong trình chỉnh sửa trước. Các nguồn Blender và Manim phải được phê duyệt trước trong **Cài đặt → Nguồn tin cậy**.

## Đo chuẩn hiệu năng phát lại

- `shrimply player performance --project project.shrimplydb` đọc thời gian trung bình trượt/P95/P99 (tính bằng nano giây) từ một phiên trình chỉnh sửa đang mở.
- `shrimply player benchmark --project project.shrimplydb --frames 120` chỉ đo lường riêng tiến trình xem trước. Lệnh này báo cáo thông lượng, độ trễ và phân tích hiệu năng theo từng giai đoạn. Thêm `--replays 1` để phát lần đầu và lặp lại một lần ở tốc độ khung hình của dự án trước các lượt đo thông lượng. Dùng `--preview-extent '[1280,720]'` để đặt giới hạn khung xem trước của tiến trình.
- `shrimply player benchmark --project project.shrimplydb --editor --frames 120 --replays 1` mở một cửa sổ trình chỉnh sửa riêng, phát 120 khung hình đầu tiên hai lần, sau đó đóng cửa sổ và báo cáo kết quả. Trình chỉnh sửa sử dụng kích thước xem trước thực tế của nó.

Cả hai chế độ đánh giá hiệu năng đều đọc dự án đã lưu. Dùng `--dry-run` để xác thực yêu cầu mà không bắt đầu phát và `--if-revision REVISION` để yêu cầu một bản sửa đổi nội dung cụ thể.

Giữ cửa sổ đánh giá hiệu năng hiển thị và không thay đổi điều khiển phát hay kích thước cửa sổ. Chế độ trình chỉnh sửa yêu cầu cơ sở dữ liệu cục bộ hoặc dự án chia sẻ. Trình chỉnh sửa phát với cài đặt âm thanh, dòng thời gian và xem trước thông thường. Một lượt chạy báo cáo giới hạn xem trước được yêu cầu theo pixel và kích thước kết cấu của từng hình ảnh được hiển thị. Kết xuất xem trước không giới hạn sẽ có phạm vi là null.

Mỗi mục trong `presentations` tương ứng với một khung hình dự án đã lên lịch. Nó ghi lại thời điểm yêu cầu, thời điểm hoàn tất của tiến trình và thời điểm hiển thị trên cửa sổ tính từ lúc bắt đầu phát. Hiển thị nghĩa là trình chỉnh sửa đã gửi bộ đệm cửa sổ tới trình tổng hợp. Điều này không đo quá trình quét hiển thị vật lý của màn hình.

- `latency_ns` đo từ mốc khung hình đã lên lịch trên đồng hồ phát đến khi hiển thị, với thời lượng yêu cầu thực tế làm cận dưới.
- `missed_frames` bao gồm các khung hình trễ, bị bỏ qua và không được hiển thị. `max_consecutive_misses` cho biết chuỗi bỏ lỡ dài nhất.
- `p95_ns` xếp hạng toàn bộ lượt chạy. Khung hình không được hiển thị sẽ xếp sau mọi độ trễ đã đo được. Nếu điều đó khiến phân vị thứ 95 rơi vào các khung hình bị thiếu, kết quả sẽ là null.
- `p95_delivery_interval_ns` đo khoảng cách giữa các hình ảnh được hiển thị liên tiếp. Các hàng thời gian trong `profile` chỉ bao gồm các mẫu gần đây nhất.
