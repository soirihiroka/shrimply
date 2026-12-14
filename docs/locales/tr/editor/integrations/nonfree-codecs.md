# Özgür Olmayan Kodekler

Linux, macOS ve Windows derlemeleri, yalıtılmış bir kodek çalışan (worker) süreci ve eşleşen bir üretici bağdaştırıcısı aracılığıyla yerel RED R3D (`.r3d`) ve Blackmagic RAW (`.braw`) kliplerini açabilir. Düzenleyici standart FFmpeg yolunu korur ve üretici SDK'ları olmadan derlenir.

## RED R3D ve Blackmagic RAW

| Biçim | Kullanılabilirlik | Kurulum |
| --- | --- | --- |
| RED R3D (`.r3d`) | Linux x86-64 Flatpak, Apple Silicon macOS uygulaması, Windows x86-64 ZIP | Çalışan ikili dosyasıyla birlikte gelir. Son kullanıcı sözleşmesini incelemek ve bağdaştırıcı ile çalışma zamanı kitaplıklarını indirmek için **Ayarlar → Entegrasyonlar → Özgür Olmayan Kodekler** bölümünü açın, ardından yeni klipler için kod çözmeyi açın veya kapatın. |
| Blackmagic RAW (`.braw`) ve özel derlemeler | Kaynaktan derleme | Çalışanı ve üretici bağdaştırıcılarını üretici SDK'larıyla derleyin, ardından `SHRIMPLY_BRAW_WORKER` veya `SHRIMPLY_RED_WORKER` değişkenini çalışan yürütülebilir dosyasına yönlendirin. Derleme bayrakları, SDK sürümleri ve paketleme ayrıntıları için [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) sayfasına bakın. |

## Kare aktarımı

Açık olan her RAW klibi kendi çalışan sürecinde çalışır. Kodu çözülmüş RGB48 CPU kareleri, ek kopyalar olmadan ödünç alınmış iceoryx2 örnekleri kullanılarak paylaşılan bellek üzerinden aktarılır. İsteğe bağlı CUDA bağdaştırıcısına ve uyumlu bir NVIDIA işleyicisine sahip Linux sistemlerde, RED klipleri CUDA IPC aracılığıyla doğrudan GPU üzerinde açılıp debayer işleminden geçirilebilir ve Vulkan'a aktarılabilir.

Üretici SDK ve çalışma zamanı lisans koşulları için [Lisanslar](../../licenses.md#nonfree-sdk-and-codec-terms) bölümüne bakın.
