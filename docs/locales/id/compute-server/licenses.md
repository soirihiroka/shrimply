# Lisensi Server Komputasi

Server komputasi itu sendiri dilisensikan di bawah GNU Affero General Public
License, versi 3 atau yang lebih baru. Lihat
[compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE).

Akselerasi GPU bergantung pada
[CUDA Toolkit dan driver tampilan](https://docs.nvidia.com/cuda/eula/) NVIDIA.
Server ini juga mengunduh bobot model pihak ketiga sesuai permintaan. Bobot tersebut tetap
tunduk pada ketentuan lisensinya masing-masing dan tidak tercakup oleh lisensi AGPL server.

## Lisensi model terbatas

<a id="minimax-h3-license"></a>

### MiniMax H3

Bobot pembuatan video MiniMax H3 diatur oleh **MiniMax H3 Community
License Agreement**. Penggunaannya dibatasi pada Wilayah yang Berlaku (Applicable Territory), yang
mengecualikan Uni Eropa, Britania Raya, Korea Selatan, dan Amerika Serikat,
dengan pembatasan tambahan pada penggunaan, distribusi, dan penggunaan komersial.
Baca [lisensi MiniMax H3 upstream](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)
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

## Model bundel dan pemberitahuan lainnya

Bobot model dan dependensi tambahan—termasuk SAM 2.1 (Apache 2.0),
PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause),
SALAD (GPLv3), dan Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers))—tercatat
di
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).
