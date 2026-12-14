# Lisanslar

Shrimply, GNU General Public License sürüm 3 veya sonraki sürümleri kapsamında lisanslanan özgür bir yazılımdır. Hesaplama sunucusu, ayrı olarak GNU Affero General Public License sürüm 3 veya sonraki sürümleri kapsamında lisanslanmıştır.

Bazı isteğe bağlı özellikler ve GPU arka uçları, ayrı lisans koşullarına sahip üretici SDK'larına, çalışma zamanlarına veya model ağırlıklarına bağlıdır. Bu koşullar üçüncü taraf bileşenler için geçerlidir ve Shrimply'nin GPL veya AGPL lisansı bunların yerini almaz.

## Özgür olmayan SDK ve kodek koşulları

| Bileşen | Koşullar |
| --- | --- |
| NVIDIA GPU arayüzleri | GPU hızlandırmalı özellikler NVIDIA'nın [CUDA Toolkit ve ekran sürücüsü](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) ve [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) bileşenlerini kullanır. Bu özellikleri derlemeden veya kullanmadan önce NVIDIA'nın koşullarını inceleyin. |
| RED R3D ve Blackmagic RAW | Kodek çalışanı ve IPC crate'i MIT lisanslıdır. Her üretici SDK'sı ve yeniden dağıtılabilir çalışma zamanı kendi koşullarını korur: [RED R3D SDK Lisans Sözleşmesi](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) ve [Blackmagic RAW SDK Sözleşmesi](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). Kurulum için [Özgür Olmayan Kodekler](editor/integrations/nonfree-codecs.md) sayfasına bakın. |
| FDK AAC | İsteğe bağlı FDK AAC derlemeleri, [FDK AAC lisansı](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE) kapsamında ayrı bildirim, kaynak kodu erişilebilirliği ve patent gereksinimleri taşır. Standart Shrimply dışa aktarımları bunun yerine özgür Shrimply AAC kütüphanesine bağlanır. |

## Diğer bileşen lisansları

- **Hesaplama Sunucusu:** [Hesaplama Sunucusu Lisansları](compute-server/licenses.md)
  AGPLv3, MiniMax H3, IndexTTS, VGGT-1B ve indirilen diğer model ağırlıklarını
  kapsar.
- **Ebi:** [Paket içi görseller ve yazı tipleri](ebi/development.md#bundled-artwork-and-fonts)
  Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX ve KaTeX
  matematik yazı tiplerini kapsar.

Tam koşullar için deponun
[ana lisansına](https://github.com/soirihiroka/shrimply/blob/main/LICENSE),
[hesaplama sunucusu lisansına](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)
ve [üçüncü taraf bildirimlerine](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
bakın.
