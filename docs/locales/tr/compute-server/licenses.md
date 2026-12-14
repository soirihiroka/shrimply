# Hesaplama Sunucusu Lisansları

Hesaplama sunucusunun kendisi GNU Affero General Public License, sürüm 3 veya
üzeri altında lisanslanmıştır. Bkz.
[compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE).

GPU hızlandırması NVIDIA'nın
[CUDA Toolkit ve görüntü sürücüsüne](https://docs.nvidia.com/cuda/eula/) dayanır.
Sunucu ayrıca talep üzerine üçüncü taraf model ağırlıklarını indirir. Bu
ağırlıklar kendi lisans koşullarına tabidir ve sunucunun AGPL lisansı
kapsamında değildir.

## Kısıtlı model lisansları

<a id="minimax-h3-license"></a>

### MiniMax H3

MiniMax H3 video oluşturma ağırlıkları **MiniMax H3 Community License
Agreement** kapsamındadır. Kullanım, Avrupa Birliği, Birleşik Krallık, Güney
Kore ve Amerika Birleşik Devletleri'ni hariç tutan Geçerli Bölge (Applicable
Territory) ile sınırlandırılmıştır ve kullanım, dağıtım ile ticari kullanıma
yönelik ek kısıtlamalar içerir. Modeli indirmeden önce [kaynak MiniMax H3
lisansını](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE) okuyun.

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 ve 2.5, **bilibili Model Use License Agreement** kapsamındadır.
Modelleri indirmeden önce sözleşmeyi okuyun:

- [Kaynak IndexTTS lisansı](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Shrimply içindeki kopya](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

VGGT_SPARK ve VGGT-1B model ağırlıkları **Creative Commons
Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)** altında
lisanslanmıştır.

## Diğer paketlenmiş modeller ve bildirimler

SAM 2.1 (Apache 2.0), PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause),
VGGT-SLAM (BSD 2-Clause), SALAD (GPLv3) ve Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)) dahil
olmak üzere ek model ağırlıkları ve bağımlılıklar
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md)
dosyasında izlenmektedir.
