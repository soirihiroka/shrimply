# macOS

## Yêu cầu

- **Hệ điều hành:** macOS 15 trở lên.
- **Phần cứng:** Máy Mac dùng chip Apple Silicon.
- **Trình quản lý gói:** [Homebrew](https://brew.sh).

## Cài đặt bằng Homebrew

Cài đặt gói cask Shrimply:

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Để cập nhật lên bản dựng mới nhất:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
```

## Lưu ý theo nền tảng

- Gói cask tự động gỡ bỏ thuộc tính kiểm dịch (quarantine) của macOS khi cài đặt
  và nâng cấp (Shrimply được ký ad-hoc).
- Shrimply mặc định dùng kiểu cửa sổ Liquid Glass trên macOS; đổi kiểu trong
  **Cài đặt → Giao diện**.
