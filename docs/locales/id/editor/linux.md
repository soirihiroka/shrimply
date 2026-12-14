# Linux

## Persyaratan

* Linux x86_64 (Fedora 44 atau yang setara).
* **GPU**: Driver Vulkan 1.3. Dekode/enkode video perangkat keras menggunakan NVDEC/NVENC di NVIDIA dan VA-API di AMD (Mesa RADV/RadeonSI) serta Intel.
* **Audio**: **PipeWire** atau **PulseAudio** (ALSA saja tidak didukung).

## Pemasangan

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-nori.flatpakref
```

Bundel Flatpak manual (`shrimply-nori-x86_64.flatpak`) juga tersedia di [GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## Pemilihan GPU

Pemilihan otomatis mencoba NVDEC, lalu VA-API, kemudian pendekodean video perangkat lunak. Untuk memilih adaptor Vulkan tertentu, atur **Pengaturan → Performa → Perangkat Akselerasi** lalu mulai ulang, atau atur `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Untuk mewajibkan backend video perangkat keras, atur `SHRIMPLY_GPU=nvdec` atau `SHRIMPLY_GPU=vaapi`.

Untuk pengurangan derau ray-tracing 3D pada GPU Intel Xe dan yang lebih baru, pasang driver GPU Level Zero dari Intel untuk Open Image Denoise.
