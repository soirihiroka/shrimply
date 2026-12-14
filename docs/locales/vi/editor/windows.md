# Windows

Windows hiện được cộng đồng hỗ trợ.

## Yêu cầu

* **Hệ điều hành**: Windows 10 trở lên (x86_64).
* **GPU**: GPU NVIDIA tương thích (từ kiến trúc Turing đến Blackwell; GTX 900 trở lên có thể
  hoạt động) với trình điều khiển NVIDIA mới nhất.

## Cài đặt

### WinGet

Chạy lệnh sau trong PowerShell khi đã cài đặt [WinGet](https://aka.ms/getwinget).

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Trong lần sử dụng đầu tiên, hãy chấp thuận lời nhắc quyền quản trị viên bằng cùng tài khoản Windows.
[Tập lệnh thiết lập](https://shrimply.pages.dev/install.ps1)
sẽ kiểm tra mã SHA-256 của chứng chỉ danh mục trước khi tin cậy nó trên máy tính này
và đăng ký nguồn Shrimply. Sau đó WinGet sẽ cài đặt Shrimply Dev cho
tài khoản của bạn. Mở một cửa sổ dòng lệnh mới để chạy `shrimply`.

Để cập nhật Shrimply Dev, hãy chạy

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### Bản ZIP di động

Tải xuống tệp ZIP cho Windows từ [GitHub Releases](https://github.com/soirihiroka/shrimply/releases),
giải nén và chạy `shrimply.exe`.
