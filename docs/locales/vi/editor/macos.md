# macOS

## Yêu cầu

- **Hệ điều hành:** macOS 15 trở lên.
- **Phần cứng:** Máy Mac dùng chip Apple Silicon hoặc Intel.

## Cài đặt trên máy Mac dùng Intel

Tải tệp `macos-x86_64.zip` từ [trang phát hành](https://github.com/soirihiroka/shrimply/releases), giải nén rồi chuyển ứng dụng vào thư mục Ứng dụng.

## Cài đặt bằng Homebrew (Apple Silicon)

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
