# Windows

Các bản dựng cho Windows được cộng đồng hỗ trợ.

## Yêu cầu

- **Hệ điều hành:** Windows 10 trở lên (x86-64).
- **GPU:** GPU NVIDIA (từ Turing đến Blackwell; GTX 900+ có thể hoạt động) với trình điều khiển NVIDIA mới nhất.
- **Trình quản lý gói:** [WinGet](https://aka.ms/getwinget) (đi kèm với Windows App Installer).

## Cài đặt bằng WinGet

Chạy tập lệnh thiết lập trong PowerShell để đăng ký nguồn WinGet của Shrimply và
cài đặt Shrimply Dev:

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Chấp thuận lời nhắc quyền quản trị viên ở lần cài đặt đầu tiên bằng cùng tài
khoản Windows, sau đó mở một cửa sổ dòng lệnh mới để sử dụng `shrimply`.

Để cập nhật lên bản dựng mới nhất:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
```

### Tệp lưu trữ di động

Ngoài ra, bạn có thể tải xuống tệp lưu trữ `.zip` cho Windows từ
[GitHub Releases](https://github.com/soirihiroka/shrimply/releases), giải nén
và chạy `shrimply.exe`.
