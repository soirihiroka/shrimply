# Cài đặt Máy chủ dự án

## Chạy bằng Docker

Tạo tệp `project-server.env` chứa thông tin đăng nhập (tài khoản này có quyền truy cập mọi dự án trên máy chủ):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Lưu `compose.yaml` cạnh `project-server.env` và khởi chạy bằng `docker compose up -d`:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:dev
    restart: unless-stopped
    env_file:
      - project-server.env
    ports:
      - "127.0.0.1:27486:27486"
    volumes:
      - shrimply-projects:/data

volumes:
  shrimply-projects:
```

Cấu hình này gắn vào `127.0.0.1:27486` để dùng cục bộ hoặc đứng sau reverse proxy. Để truy cập trực tiếp qua mạng LAN kèm tính năng khám phá DNS-SD, hãy thay `ports` bằng `network_mode: host` và đặt `SHRIMPLY_PROJECT_SERVER_NAME` để Docker không báo cáo ID container.

## Lưu trữ

Máy chủ lưu `/data/projects.sqlite` (siêu dữ liệu và văn bản nhúng) cùng với `/data/projects.sqlite.blobs/` (phương tiện định địa chỉ theo nội dung, được suy ra bằng cách thêm `.blobs` vào sau đường dẫn cơ sở dữ liệu).

Để gắn kết (bind-mount) các thư mục máy chủ thay vì volume có tên, hãy cấp quyền ghi cho UID/GID `10001` của container (ví dụ `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) và gắn vào `/data` (tùy chọn gắn ổ đĩa thứ hai vào `/data/projects.sqlite.blobs`). Hãy dừng máy chủ trước khi sao lưu hoặc di chuyển cả hai đường dẫn cùng nhau.

## Cấu hình

### Biến môi trường

| Biến | Bắt buộc | Mặc định | Mô tả |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Có | — | Tên đăng nhập (không rỗng, không chứa `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Có | — | Mật khẩu đăng nhập (không rỗng). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | Không | Tên máy chủ (Hostname) | Tên hiển thị cho `GET /v1`, danh mục và khám phá LAN (tối đa 80 ký tự). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | Không | Bật (không phải loopback) | Đặt thành `0` để tắt DNS-SD trong mạng LAN (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | Không | Tắt | Đường dẫn Unix socket từ `packaging/project-server-maintenance.py` để khởi động lại/nâng cấp từ xa. |
| `SHRIMPLY_BUILD_GIT_HASH` | Không | — | Mã SHA commit 40 ký tự được trả về bởi `GET /v1` và `--build-info` (bắt buộc cho bảo trì từ xa). |

### Tham số CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

- `LISTEN_ADDRESS` mặc định là `0.0.0.0:27486`.
- `DATABASE_PATH` mặc định là `/data/projects.sqlite` trong Docker.
- `--version` và `--build-info` in siêu dữ liệu phiên bản/giao thức rồi thoát.

## Kết nối từ Shrimply

1. Thêm URL máy chủ (ví dụ `http://127.0.0.1:27486`) trong **Cài đặt → Máy chủ → Máy chủ dự án** và đăng nhập (hoặc dùng `shrimply project login`). Tên máy chủ trần (không ghi giao thức) sẽ thử HTTPS trước, sau đó đến HTTP trên cổng `27486`.
2. [Tạo hoặc mở một dự án chia sẻ](index.md#shared-projects) từ trình khởi chạy.

Khi chạy sau reverse proxy, hãy kết thúc HTTPS tại proxy và chuyển tiếp `GET /v1`, `/shrimply.project.v4.ProjectSignIn/*` cùng `/shrimply.project.v4.ProjectService/*` qua HTTP/2 không mã hóa (loại bỏ mọi tiền tố đường dẫn URL).

## Khởi động lại và nâng cấp từ xa

Trên máy chủ Linux chạy Docker Compose, khởi chạy trình quản lý bảo trì:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Gắn kết `./project-server-maintenance:/maintenance` vào container (không gắn trực tiếp tệp socket), đặt `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` và chuyển tiếp `/shrimply.project.maintenance.v1.ProjectMaintenance/*` nếu sử dụng reverse proxy.

| Tùy chọn | Mặc định | Mô tả |
| --- | --- | --- |
| `--compose-file` | Bắt buộc | Đường dẫn tới `compose.yaml`. |
| `--socket` | Bắt buộc | Đường dẫn máy chủ cho Unix socket. |
| `--service` | `shrimply-project-server` | Tên dịch vụ trong Compose. |
| `--server-uid` | `10001` | UID máy chủ được phép kết nối đến socket. |
| `--pull` | Tắt | Kiểm tra registry mỗi 5 phút để nâng cấp (nếu không bật, sẽ kiểm tra ảnh cục bộ mỗi 15 giây để khởi động lại). |
