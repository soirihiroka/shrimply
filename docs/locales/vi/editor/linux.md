# Linux

## Yêu cầu

- **Hệ điều hành:** Linux x86-64 (Fedora 44 hoặc tương đương).
- **GPU:** Trình điều khiển Vulkan 1.3, sử dụng NVDEC/NVENC trên NVIDIA hoặc VA-API trên AMD (Mesa RADV/RadeonSI) và Intel.
- **Âm thanh:** PipeWire hoặc PulseAudio (không hỗ trợ chỉ dùng ALSA).
- **Trình quản lý gói:** [Flatpak](https://flatpak.org).

## Cài đặt bằng Flatpak

Cài đặt Shrimply Tumbleweed (bản dựng cập nhật liên tục từ `main`) cho tài khoản người dùng của bạn:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-tumbleweed.flatpakref
```

Để cài đặt Shrimply Dev (bản dựng phát triển tích cực từ `dev`) song song với Tumbleweed:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-dev.flatpakref
```

Để cập nhật lên các bản dựng mới nhất:

```console
$ flatpak update dev.shrimply.Shrimply dev.shrimply.Shrimply.Dev
```

### Gói cài đặt thủ công

Các gói độc lập `shrimply-x86_64.flatpak` (Tumbleweed) và `shrimply-dev-x86_64.flatpak` (Dev) cũng có sẵn trên [GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## Chọn GPU

Shrimply tự động thử NVDEC trước, sau đó đến VA-API rồi giải mã video bằng phần
mềm. Để chọn một bộ điều hợp Vulkan cụ thể, hãy thay đổi
**Cài đặt → Hiệu năng → Thiết bị tăng tốc** rồi khởi động lại, hoặc đặt
`SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Đặt `SHRIMPLY_GPU=nvdec` hoặc
`SHRIMPLY_GPU=vaapi` để bắt buộc giải mã phần cứng.

Để khử nhiễu dò tia 3D trên GPU Intel Xe trở lên, hãy cài đặt trình điều khiển
GPU Intel Level Zero cho Open Image Denoise.
