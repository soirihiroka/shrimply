# macOS

## Yêu cầu

- **Hệ điều hành:** macOS 15 trở lên.
- **Phần cứng:** Máy Mac Apple Silicon hoặc Intel có Metal và VideoToolbox.

## Cài đặt trên máy Mac dùng Intel

Tải xuống tệp nén `macos-x86_64.zip` cho kênh của bạn từ [Bản phát hành](https://github.com/soirihiroka/shrimply/releases), giải nén và di chuyển ứng dụng vào Applications. Các bản dựng này sử dụng chữ ký ad-hoc. Các bản tải xuống RED và Blackmagic RAW tùy chọn chỉ khả dụng cho Apple Silicon trên macOS.

## Cài đặt bằng Homebrew (Apple Silicon)

Cài đặt Shrimply Tumbleweed (bản dựng cập nhật liên tục từ `main`):

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Để cài đặt Shrimply Dev (bản dựng phát triển tích cực từ `dev`) song song với Tumbleweed dưới tên `Shrimply Dev.app`:

```console
$ brew install --cask soirihiroka/tap/shrimply-dev
```

Để cập nhật lên các bản dựng mới nhất:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
$ brew upgrade --cask soirihiroka/tap/shrimply-dev
```

## Lưu ý theo nền tảng

- Cả hai cask đều tự động xóa thuộc tính cách ly của macOS khi cài đặt và nâng cấp (Shrimply được ký ad-hoc).
- Shrimply mặc định sử dụng kiểu cửa sổ Liquid Glass trên macOS; bạn có thể đổi kiểu trong **Cài đặt → Giao diện**.
