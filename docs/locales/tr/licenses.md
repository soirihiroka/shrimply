# Lisanslar

Shrimply, GNU General Public License sürüm 3 veya sonraki sürümleri kapsamında
lisanslanan özgür bir yazılımdır. [Hesaplama sunucusu](servers/compute-server.md),
ayrı olarak GNU Affero General Public License sürüm 3 veya sonraki sürümleri
kapsamında lisanslanmıştır.

İsteğe bağlı GPU arka uçları, kodekler ve indirilen model ağırlıkları kendi
lisans koşullarına tabidir; bu koşullar söz konusu üçüncü taraf bileşenler için
geçerlidir ve Shrimply'nin GPL veya AGPL lisansı bunların yerini almaz.

## Özgür olmayan SDK ve kodek koşulları

| Bileşen | Koşullar |
| --- | --- |
| NVIDIA GPU arayüzleri | GPU hızlandırmalı özellikler NVIDIA'nın [CUDA Toolkit ve ekran sürücüsü](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) ve [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) bileşenlerini kullanır. Bu özellikleri derlemeden veya kullanmadan önce NVIDIA'nın koşullarını inceleyin. |
| RED R3D ve Blackmagic RAW | Kodek çalışanı ve IPC crate'i MIT lisanslıdır. Her üretici SDK'sı ve yeniden dağıtılabilir çalışma zamanı kendi koşullarını korur: [RED R3D SDK Lisans Sözleşmesi](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) ve [Blackmagic RAW SDK Sözleşmesi](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). Kurulum için [Özgür Olmayan Kodekler](editor/integrations/nonfree-codecs.md) sayfasına bakın. |
| FDK AAC | İsteğe bağlı FDK AAC derlemeleri, [FDK AAC lisansı](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE) kapsamında ayrı bildirim, kaynak kodu erişilebilirliği ve patent gereksinimleri taşır. Standart Shrimply dışa aktarımları bunun yerine özgür Shrimply AAC kütüphanesine bağlanır. |

## Hesaplama sunucusu ve model ağırlıkları

Hesaplama sunucusunun kendisi GNU Affero General Public License, sürüm 3 veya
sonrası altında lisanslanmıştır
([compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)).
İndirilen üçüncü taraf model ağırlıkları kendi lisans sözleşmelerini korur:

<a id="minimax-h3-license"></a>

### MiniMax H3

MiniMax H3 video oluşturma ağırlıkları **MiniMax H3 Community License
Agreement** kapsamındadır. Kullanım, Avrupa Birliği, Birleşik Krallık, Güney
Kore ve Amerika Birleşik Devletleri'ni hariç tutan Geçerli Bölge (Applicable
Territory) ile sınırlandırılmıştır ve kullanım, dağıtım ile ticari kullanıma
yönelik ek kısıtlamalar içerir. Modeli indirmeden önce [kaynak MiniMax H3
lisansını](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)
okuyun.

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

### Diğer modeller ve bildirimler

SAM 2.1 (Apache 2.0), PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause),
VGGT-SLAM (BSD 2-Clause), SALAD (GPLv3) ve Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)) dahil
olmak üzere ek model ağırlıkları ve bağımlılıklar
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md)
dosyasında listelenmiştir.

## Ebi ile paketlenen görseller ve yazı tipleri

Ebi, açık kaynak lisansları altında üçüncü taraf simge katalogları ve matematik
yazı tiplerini paketler; Microsoft Fluent UI System Icons, Google Material
Symbols, RaTeX ve KaTeX yazı tipi bildirimlerinin bağlantıları için
[Ebi Geliştirme](ebi/development.md#bundled-artwork-and-fonts) sayfasına, tam
koşullar için ise deponun
[ana lisansına](https://github.com/soirihiroka/shrimply/blob/main/LICENSE) ve
[üçüncü taraf bildirimlerine](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
bakın.
