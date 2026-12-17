# Máy chủ dự án

Lưu trữ các dự án Shrimply chia sẻ, lịch sử phiên bản, phương tiện đồng bộ và
phiên ghi hình trực tiếp trên máy cục bộ hoặc máy từ xa (cổng mặc định `27486`).

## Chạy bằng Docker Compose

Tạo tệp `project-server.env` chứa thông tin đăng nhập (tài khoản này có quyền
truy cập vào mọi dự án trên máy chủ):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Lưu `compose.yaml` cạnh `project-server.env` và khởi động container bằng
`docker compose up -d`:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:tumbleweed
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

Cấu hình này gắn vào `127.0.0.1:27486` cho truy cập cục bộ hoặc qua reverse
proxy. Để truy cập trực tiếp trong mạng LAN với tính năng tự động khám phá
DNS-SD, hãy thay `ports` bằng `network_mode: host` và đặt
`SHRIMPLY_PROJECT_SERVER_NAME` để Docker không quảng bá ID của container.

## Kết nối Shrimply

1. Mở **Cài đặt → Máy chủ → Máy chủ dự án**, thêm URL máy chủ (chẳng hạn
   `http://127.0.0.1:27486`) và đăng nhập, hoặc chạy `shrimply project login` từ
   [CLI](../editor/cli.md). Tên máy chủ thuần sẽ thử HTTPS trước, sau đó thử
   HTTP trên cổng `27486`.
2. Chọn máy chủ dưới mục **Vị trí** khi tạo dự án mới, hoặc mở dự án chia sẻ
   hiện có từ trình khởi chạy.

Phía sau reverse proxy, hãy kết thúc HTTPS và chuyển tiếp `GET /v1`,
`/shrimply.project.v4.ProjectSignIn/*` cùng
`/shrimply.project.v4.ProjectService/*` qua HTTP/2 không mã hóa, đồng thời loại
bỏ mọi tiền tố đường dẫn URL.

## Dự án chia sẻ và lịch sử phiên bản

Người cộng tác giữ đầu phát và vùng chọn độc lập. Các chỉnh sửa không chồng
chéo sẽ tự động hợp nhất vào phiên bản mới nhất; chỉnh sửa trực tiếp yêu cầu
kết nối tới máy chủ.

- Dùng **Lưu thành** để xuất một tệp `.shrimp` độc lập cùng thư mục `.media`
  đi kèm (luôn di chuyển cả hai cùng nhau).
- Kết xuất cảnh [Blender](../editor/integrations/blender.md) và
  [Manim](../editor/integrations/manim.md) thành tệp phương tiện trước khi thêm
  vào dự án chia sẻ.
- **Cài đặt → Bộ nhớ đệm → Xóa** xóa phương tiện đã tải cục bộ và tài nguyên
  Ebi từ xa đã ghim mà không ảnh hưởng tới lưu trữ trên máy chủ.

### Lịch sử phiên bản qua CLI

Hãy nâng cấp Shrimply và máy chủ dự án cùng nhau. Chỉ định dự án chia sẻ trong
CLI bằng `SERVER_URL#PROJECT_UUID`:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Bỏ `--dry-run` để xuất bản phiên bản đã khôi phục làm phiên bản mới nhất
(`--expected-head` sẽ hủy thao tác nếu có chỉnh sửa mới hơn đã được đẩy lên
trong lúc đó).

### Tệp văn bản nhúng trong dự án

Dự án có thể nhúng tập lệnh và dữ liệu văn bản theo đường dẫn phân biệt chữ hoa
chữ thường:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Tập lệnh Ebi nhúng phân giải các lệnh nhập tương đối trong cây tệp dự án, và
tài nguyên HTTP từ xa do tập lệnh Ebi chia sẻ tải về sẽ được ghim trên máy chủ
cho tất cả người cộng tác.

## Lưu trữ, cấu hình và nâng cấp

Container lưu `/data/projects.sqlite` cùng với `/data/projects.sqlite.blobs/`.
Để bind-mount thư mục máy chủ thay vì dùng volume có tên, hãy cấp quyền ghi cho
UID/GID `10001` (ví dụ: `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`)
và gắn vào `/data`. Dừng máy chủ trước khi sao lưu hoặc di chuyển đồng thời cả
hai đường dẫn.

### Biến môi trường và CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

`LISTEN_ADDRESS` mặc định là `0.0.0.0:27486`; `DATABASE_PATH` mặc định là
`/data/projects.sqlite` trong Docker (`--version` và `--build-info` in siêu dữ
liệu phiên bản rồi thoát).

| Biến | Bắt buộc | Mặc định | Mô tả |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Có | Không | Tên đăng nhập (không rỗng, không chứa `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Có | Không | Mật khẩu đăng nhập (không rỗng). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | Không | Tên máy chủ | Tên hiển thị cho danh mục và khám phá mạng LAN (tối đa 80 ký tự). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | Không | Bật (không phải loopback) | Đặt thành `0` để tắt DNS-SD trong LAN (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | Không | Tắt | Đường dẫn socket Unix từ `packaging/project-server-maintenance.py` để khởi động lại/nâng cấp từ xa. |
| `SHRIMPLY_BUILD_GIT_HASH` | Không | Không | Mã SHA commit 40 ký tự cần thiết để xác minh bảo trì từ xa. |

### Khởi động lại và nâng cấp từ xa

Trên máy chủ Linux chạy Docker Compose, chạy trình quản lý bảo trì song song
với Compose:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Bind-mount `./project-server-maintenance:/maintenance` vào container (gắn thư
mục, không gắn trực tiếp tệp socket), đặt
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock`, và
chuyển tiếp `/shrimply.project.maintenance.v1.ProjectMaintenance/*` nếu dùng
reverse proxy.

| Tùy chọn | Mặc định | Mô tả |
| --- | --- | --- |
| `--compose-file` | Bắt buộc | Đường dẫn đến `compose.yaml`. |
| `--socket` | Bắt buộc | Đường dẫn trên máy chủ cho socket Unix. |
| `--service` | `shrimply-project-server` | Tên dịch vụ Compose. |
| `--server-uid` | `10001` | UID trên máy chủ được phép kết nối tới socket. |
| `--pull` | Tắt | Kiểm tra registry mỗi 5 phút để tìm bản nâng cấp (nếu không thì kiểm tra ảnh cục bộ mỗi 15 giây để khởi động lại). |
