# Linux

## Yêu cầu

* Linux x86_64 (Fedora 44 hoặc tương đương).
* **GPU**: Trình điều khiển Vulkan 1.3. Giải mã/mã hóa video phần cứng sử dụng NVDEC/NVENC trên NVIDIA và VA-API trên AMD (Mesa RADV/RadeonSI) cùng Intel.
* **Âm thanh**: **PipeWire** hoặc **PulseAudio** (không hỗ trợ chỉ dùng ALSA).

## Cài đặt

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-nori.flatpakref
```

Các gói Flatpak thủ công (`shrimply-nori-x86_64.flatpak`) cũng có sẵn trên [GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## Chọn GPU

Chế độ tự động chọn sẽ thử NVDEC trước, sau đó đến VA-API rồi giải mã video bằng phần mềm. Để chọn một bộ điều hợp Vulkan cụ thể, thiết lập **Cài đặt → Hiệu năng → Thiết bị tăng tốc** rồi khởi động lại, hoặc đặt `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Để yêu cầu bắt buộc một backend video phần cứng, đặt `SHRIMPLY_GPU=nvdec` hoặc `SHRIMPLY_GPU=vaapi`.

Để khử nhiễu dò tia 3D trên GPU Intel Xe trở lên, hãy cài đặt trình điều khiển GPU Intel Level Zero cho Open Image Denoise.
