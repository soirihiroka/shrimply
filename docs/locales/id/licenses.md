# Lisensi

Shrimply adalah perangkat lunak bebas yang dilisensikan di bawah GNU General
Public License, versi 3 atau yang lebih baru. [Server komputasi](servers/compute-server.md)
dilisensikan secara terpisah di bawah GNU Affero General Public License, versi 3
atau yang lebih baru.

Backend GPU opsional, kodek, dan bobot model yang diunduh memiliki ketentuan
lisensinya sendiri, yang berlaku untuk komponen pihak ketiga tersebut dan tidak
digantikan oleh lisensi GPL atau AGPL milik Shrimply.

## Ketentuan SDK dan kodek tidak bebas

| Komponen | Ketentuan |
| --- | --- |
| Antarmuka GPU NVIDIA | Fitur yang dipercepat GPU menggunakan [CUDA Toolkit dan driver tampilan](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk), dan [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) milik NVIDIA. Tinjau ketentuan NVIDIA sebelum membangun atau menggunakan fitur-fitur tersebut. |
| RED R3D dan Blackmagic RAW | Worker codec dan crate IPC dilisensikan di bawah MIT. Setiap SDK vendor dan runtime yang dapat didistribusikan ulang tetap memiliki ketentuannya sendiri: [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) dan [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). Lihat [Kodek Tidak Bebas](editor/integrations/nonfree-codecs.md) untuk penyiapannya. |
| FDK AAC | Build FDK AAC opsional membawa pemberitahuan, ketersediaan sumber, dan persyaratan paten terpisah di bawah [lisensi FDK AAC](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). Sebagai gantinya, ekspor standar Shrimply menautkan pustaka bebas Shrimply AAC. |

## Server komputasi dan bobot model

Server komputasi itu sendiri dilisensikan di bawah GNU Affero General Public
License, versi 3 atau yang lebih baru
([compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)).
Bobot model pihak ketiga yang diunduh tetap tunduk pada perjanjian lisensinya
masing-masing:

<a id="minimax-h3-license"></a>

### MiniMax H3

Bobot pembuatan video MiniMax H3 diatur oleh **MiniMax H3 Community License
Agreement**. Penggunaannya dibatasi pada Wilayah yang Berlaku (yang
mengecualikan Uni Eropa, Britania Raya, Korea Selatan, dan Amerika Serikat),
dengan pembatasan tambahan pada penggunaan, distribusi, dan penggunaan
komersial. Baca [lisensi MiniMax H3 upstream](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)
sebelum mengunduh model.

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 dan 2.5 diatur oleh **bilibili Model Use License Agreement**.
Baca perjanjian tersebut sebelum mengunduh model:

- [Lisensi IndexTTS upstream](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Salinan yang disertakan di Shrimply](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

Bobot model VGGT_SPARK dan VGGT-1B dilisensikan di bawah **Creative Commons
Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)**.

### Model dan pemberitahuan lainnya

Bobot model dan dependensi tambahan—termasuk SAM 2.1 (Apache 2.0),
PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause),
SALAD (GPLv3), dan Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers))—tercantum
di
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).

## Karya seni dan fon bawaan Ebi

Ebi menyertakan katalog ikon dan fon matematika pihak ketiga di bawah lisensi
sumber terbuka; lihat
[Pengembangan Ebi](ebi/development.md#bundled-artwork-and-fonts) untuk tautan ke
pemberitahuan Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX,
dan fon KaTeX, serta lihat
[lisensi utama](https://github.com/soirihiroka/shrimply/blob/main/LICENSE) dan
[pemberitahuan pihak ketiga](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
di repositori untuk ketentuan selengkapnya.
