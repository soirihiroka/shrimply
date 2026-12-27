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

Cả hai lệnh đều trả về một `target` mà bạn có thể truyền vào `--project` hoặc đặt qua `SHRIMPLY_PROJECT` (một đường dẫn `.shrimp` cục bộ hoặc `SERVER_URL#PROJECT_UUID`). Đặt `SHRIMPLY_CLIP` thành UUID của clip từ `clips list` để tránh lặp lại mục tiêu clip. Các cờ chỉ định rõ ràng sẽ ghi đè giá trị môi trường mặc định.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

## Kết xuất dự án

Kết xuất một dự án `.shrimp` mà không cần mở trình chỉnh sửa (nếu có phiên đang mở, quá trình kết xuất sẽ dùng bản chụp hiện tại của phiên đó):

```console
$ shrimply render --project project.shrimp -o video.mp4
$ shrimply render --help
```

Hãy nhập các [dòng thời gian bên ngoài](interchange.md) và lưu chúng thành tệp `.shrimp` trong trình chỉnh sửa trước. Các nguồn Blender và Manim phải được phê duyệt trước trong **Cài đặt → Nguồn đáng tin cậy**.

## Đo chuẩn hiệu năng phát lại

- `shrimply player performance --project project.shrimp` đọc thời gian trung bình trượt/P95/P99 (tính bằng nano giây) từ một phiên trình chỉnh sửa đang mở.
- `shrimply player benchmark --project project.shrimp --frames 120` chạy các lượt đo không giao diện ở trạng thái lạnh và nóng trên worker xem trước gốc, rồi báo cáo thông lượng, độ trễ và phân tích hiệu năng theo từng giai đoạn.
