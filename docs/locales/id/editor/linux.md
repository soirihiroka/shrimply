# Linux

## Persyaratan

- **OS:** Linux x86-64 (Fedora 44 atau yang setara).
- **GPU:** Driver Vulkan 1.3, menggunakan NVDEC/NVENC di NVIDIA atau VA-API di AMD (Mesa RADV/RadeonSI) dan Intel.
- **Audio:** PipeWire atau PulseAudio (ALSA saja tidak didukung).
- **Pengelola paket:** [Flatpak](https://flatpak.org).

## Pasang dengan Flatpak

Instal Shrimply Tumbleweed (build bergulir dari `main`) untuk akun pengguna Anda:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-tumbleweed.flatpakref
```

Untuk menginstal Shrimply Dev (build pengembangan aktif dari `dev`) berdampingan dengan Tumbleweed:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-dev.flatpakref
```

Untuk memperbarui ke build terbaru:

```console
$ flatpak update dev.shrimply.Shrimply dev.shrimply.Shrimply.Dev
```

### Bundel manual

Paket mandiri `shrimply-x86_64.flatpak` (Tumbleweed) dan `shrimply-dev-x86_64.flatpak` (Dev) juga tersedia di [GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## Pemilihan GPU

Shrimply otomatis mencoba NVDEC, lalu VA-API, kemudian pendekodean video
perangkat lunak. Untuk memilih adaptor Vulkan tertentu, ubah
**Pengaturan → Performa → Perangkat Akselerasi** lalu mulai ulang, atau atur
`SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Atur `SHRIMPLY_GPU=nvdec` atau
`SHRIMPLY_GPU=vaapi` untuk mewajibkan pendekodean perangkat keras.

Untuk pengurangan derau ray-tracing 3D pada GPU Intel Xe dan yang lebih baru,
pasang driver GPU Level Zero dari Intel untuk Open Image Denoise.
