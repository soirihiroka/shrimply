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

Cơ sở dữ liệu trên máy tính và dự án chia sẻ dùng chung một biểu đồ lịch sử. Mở **Cài đặt dự án → Lịch sử** trong trình chỉnh sửa hoặc **Thuộc tính → Lịch sử** trong trình khởi chạy. Biểu đồ hiển thị tất cả các nhánh, bản sửa đổi mới nhất ở trên cùng. Mỗi chấm là một bản sửa đổi. Lần theo đường màu xuống dưới để xem nhánh bắt đầu từ đâu. **HEAD** đánh dấu nhánh đang mở và biểu tượng ngôi sao đánh dấu nhánh mặc định.

Chọn một bản sửa đổi để xem mô tả và các thay đổi so với bản gốc ngay bên dưới biểu đồ. Mỗi thuộc tính được chỉnh sửa hiển thị cả giá trị cũ và mới, ví dụ **Chiều rộng vùng vẽ** 1920 → 1080. Chọn một nhánh hoặc điểm kiểm tra ở thanh bên để chuyển nhanh đến đó. Nhấp chuột phải vào một hàng hoặc mở trình đơn **⋮** để thao tác với bản sửa đổi đó. **So sánh từ đây** dùng bản sửa đổi đã chọn làm điểm bắt đầu cho đến khi bạn dừng so sánh.

Dùng các mũi tên để mở rộng hoặc thu gọn các chỉnh sửa. Điểm phân nhánh vẫn hiển thị ngay cả khi nhóm của nó đang thu gọn. Biểu đồ chỉ hiển thị các chỉnh sửa kế thừa một lần, trên nhánh nơi chúng được thực hiện.

- **Xem trước** mở một bản sao chỉ đọc trong một cửa sổ máy tính riêng biệt.
- **Chuyển phiên bản** mở một bản sao có thể chỉnh sửa của bất kỳ bản sửa đổi nào. Thay đổi đầu tiên bạn lưu sẽ tạo một nhánh tại bản sửa đổi đó. Đóng mà không chỉnh sửa sẽ không tạo nhánh mới.
- Chọn một bản sửa đổi để mở nhánh của nó, đổi tên hoặc **Đặt làm mặc định**. Thay đổi nhánh mặc định sẽ ảnh hưởng đến các lần mở sau. Những người chỉnh sửa đang làm việc trên một nhánh vẫn sẽ ở nguyên nhánh đó.
- **Tạo điểm kiểm tra…** đặt tiêu đề và mô tả tùy chọn cho một bản sửa đổi. Điểm kiểm tra nhóm mọi chỉnh sửa kể từ điểm kiểm tra trước đó, bao gồm cả công việc của cộng tác viên. Các chỉnh sửa sau đó tạo thành một nhóm ở đầu nhánh. Mở rộng bất kỳ nhóm nào để so sánh, chuyển sang hoặc tạo điểm kiểm tra trên một chỉnh sửa riêng lẻ. Trạng thái mở rộng chỉ áp dụng cục bộ cho chế độ xem của bạn.
- Một điểm kiểm tra xuất hiện trên mọi nhánh có chứa bản sửa đổi đó. Ví dụ, thêm điểm kiểm tra tại bản sửa đổi 20 giữa các điểm kiểm tra tại bản sửa đổi 10 và 30 sẽ tách nhóm thành 11–20 và 21–30 trên lịch sử tuyến tính. Xóa điểm kiểm tra đó sẽ gộp các nhóm lại. Mọi bản sửa đổi vẫn luôn khả dụng.

Các cộng tác viên trên cùng một nhánh giữ đầu phát và vùng chọn độc lập. Shrimply tự động áp dụng các chỉnh sửa tương thích lên bản sửa đổi mới nhất. Nếu các chỉnh sửa đồng thời xung đột, **Lưu thành nhánh mới** sẽ bảo toàn bản nháp của bạn trên một nhánh riêng và mở nhánh đó. **Tải lại nhánh** sẽ yêu cầu xác nhận trước khi thay thế bản nháp của bạn bằng phiên bản chia sẻ. Chỉnh sửa trực tiếp yêu cầu kết nối máy chủ. Mỗi bản sửa đổi có tối đa một bản gốc. Không hỗ trợ gộp giữa các nhánh.

- **Lưu thành…** lưu bản sửa đổi chia sẻ hiện tại thành một dự án `.shrimplydb` cục bộ mới hoặc bản chụp dự án `.shrimp`. Lịch sử máy chủ vẫn nằm trên máy chủ. Hãy giữ thư mục `.media` liền kề đi kèm với tệp đã lưu.
- Các cảnh [Blender](../editor/integrations/blender.md) và [Manim](../editor/integrations/manim.md) chỉ được hỗ trợ trong các dự án cục bộ trên máy tính—chúng chạy các công cụ cục bộ bên ngoài và dựa vào các tệp nhập cục bộ hoặc tài nguyên bên ngoài không được đóng gói trên máy chủ. Hãy kết xuất chúng thành tệp phương tiện trước khi thêm vào dự án chia sẻ.
- **Cài đặt → Bộ nhớ đệm → Xóa bỏ** xóa các phương tiện đã tải xuống cục bộ và các tài nguyên Ebi từ xa đã ghim mà không ảnh hưởng đến bộ nhớ trên máy chủ.

### Lịch sử phiên bản qua CLI

Hãy nâng cấp Shrimply và máy chủ dự án cùng nhau. Tham chiếu đến một dự án chia sẻ trong CLI bằng `SERVER_URL#PROJECT_UUID` để theo nhánh mặc định hiện tại của nó.

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history branches
shrimply --project "$shared_project" project history list --grouped
shrimply --project "$shared_project" project history checkout --revision 8
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history checkpoint --revision 12 --name 'Review cut' --description 'Trimmed the opening scene'
shrimply --project "$shared_project" --dry-run project history remove-checkpoint --revision 12
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Dùng `target` trả về từ `checkout` hoặc `branches` làm đối số `--project` tiếp theo để giữ nguyên nhánh đó. Mỗi lần checkout sẽ tạo một target mới. Hãy tái sử dụng cùng một target để tiếp tục chỉnh sửa nó. Dùng `project history rename-branch --branch UUID --name NAME` và `project history make-default --branch UUID` với ID nhánh từ `branches`. Bỏ qua `--grouped` để liệt kê mọi chỉnh sửa.

Bỏ qua `--dry-run` trên `restore` để xuất bản bản sửa đổi đã khôi phục thành đầu nhánh mới (`--expected-head` sẽ hủy bỏ nếu có chỉnh sửa mới hơn xuất hiện trong lúc đó).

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

Bộ chứa lưu trữ `/data/projects.sqlite` cùng với `/data/projects.sqlite.blobs/`. Để gắn kết (bind-mount) thư mục máy chủ thay vì dùng volume có tên, hãy cấp quyền ghi cho UID/GID `10001` (ví dụ: `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) và gắn vào `/data`. Dừng máy chủ trước khi sao lưu hoặc di chuyển cả hai đường dẫn cùng nhau.

Nâng cấp trình chỉnh sửa và máy chủ cùng nhau cho giao thức dự án 7. Sao lưu cả hai đường dẫn trước lần khởi chạy đầu tiên. Quá trình nâng cấp đặt các bản sửa đổi hiện có lên **Main**, giữ nguyên ID của chúng và chuyển tên phiên bản hiện có thành điểm kiểm tra. Để quay lại phiên bản cũ, hãy khôi phục cơ sở dữ liệu và thư mục blobs trước khi nâng cấp cùng nhau.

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
