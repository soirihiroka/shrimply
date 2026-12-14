# Lisensi

Shrimply adalah perangkat lunak bebas yang dilisensikan di bawah GNU General Public License,
versi 3 atau yang lebih baru. Server komputasi dilisensikan secara terpisah di bawah GNU
Affero General Public License, versi 3 atau yang lebih baru.

Beberapa fitur opsional dan backend GPU bergantung pada SDK vendor, runtime, atau
bobot model dengan ketentuan lisensi terpisah. Ketentuan tersebut berlaku untuk
komponen pihak ketiga dan tidak digantikan oleh lisensi GPL atau AGPL milik Shrimply.

## Ketentuan SDK dan codec nonbebas

| Komponen | Ketentuan |
| --- | --- |
| Antarmuka GPU NVIDIA | Fitur yang dipercepat GPU menggunakan [CUDA Toolkit dan driver tampilan](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk), dan [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) milik NVIDIA. Tinjau ketentuan NVIDIA sebelum membangun atau menggunakan fitur-fitur tersebut. |
| RED R3D dan Blackmagic RAW | Worker codec dan crate IPC dilisensikan di bawah MIT. Setiap SDK vendor dan runtime yang dapat didistribusikan ulang tetap memiliki ketentuannya sendiri: [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) dan [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). Lihat [Codec Nonbebas](editor/integrations/nonfree-codecs.md) untuk penyiapannya. |
| FDK AAC | Build FDK AAC opsional membawa pemberitahuan, ketersediaan sumber, dan persyaratan paten terpisah di bawah [lisensi FDK AAC](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). Sebagai gantinya, ekspor standar Shrimply menautkan pustaka bebas Shrimply AAC. |

## Lisensi komponen lainnya

- **Server Komputasi:** [Lisensi Server Komputasi](compute-server/licenses.md)
  mencakup AGPLv3, MiniMax H3, IndexTTS, VGGT-1B, dan bobot model unduhan
  lainnya.
- **Ebi:** [Karya seni dan fon bawaan](ebi/development.md#bundled-artwork-and-fonts)
  mencakup Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX, dan
  fon matematika KaTeX.

Lihat
[lisensi utama](https://github.com/soirihiroka/shrimply/blob/main/LICENSE),
[lisensi server komputasi](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE),
dan [pemberitahuan pihak ketiga](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
di repositori untuk ketentuan selengkapnya.
