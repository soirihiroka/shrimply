# Windows

Các bản dựng cho Windows được cộng đồng hỗ trợ.

## Yêu cầu

- **Hệ điều hành:** Windows 10 trở lên (x86-64).
- **GPU:** GPU NVIDIA (từ Turing đến Blackwell; GTX 900+ có thể hoạt động) với trình điều khiển NVIDIA mới nhất.
- **Trình quản lý gói:** [WinGet](https://aka.ms/getwinget) (đi kèm với Windows App Installer).

## Cài đặt bằng WinGet

Chạy tập lệnh thiết lập trong PowerShell để đăng ký nguồn WinGet của Shrimply và cài đặt Shrimply Tumbleweed (bản dựng cập nhật liên tục từ `main`):

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Để cài đặt Shrimply Dev (bản dựng phát triển tích cực từ `dev`) song song với Tumbleweed (cung cấp lệnh `shrimply-dev`):

```powershell
irm https://shrimply.pages.dev/install-dev.ps1 | iex
```

Phê duyệt lời nhắc quản trị viên trong lần cài đặt đầu tiên bằng cùng tài khoản Windows, sau đó mở cửa sổ dòng lệnh mới để sử dụng `shrimply` (hoặc `shrimply-dev`).

Để cập nhật lên các bản dựng mới nhất:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### Tệp lưu trữ di động

Ngoài ra, hãy tải xuống tệp nén `.zip` cho Windows (`shrimply-windows-x86_64.zip` cho Tumbleweed hoặc `shrimply-dev-windows-x86_64.zip` cho Dev) từ [GitHub Releases](https://github.com/soirihiroka/shrimply/releases), giải nén và chạy `shrimply.exe` cho Tumbleweed hoặc `shrimply-dev.exe` cho Dev.
