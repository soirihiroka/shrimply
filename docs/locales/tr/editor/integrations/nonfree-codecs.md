# Özgür Olmayan Kodekler

Linux, macOS ve Windows masaüstü derlemeleri, tescilli üretici SDK'larını ana
düzenleyici ikili dosyasına dahil etmeden yalıtılmış bir çalışan (worker) süreci
aracılığıyla yerel RED R3D (`.r3d`) ve Blackmagic RAW (`.braw`) görüntülerinin
kodunu çözebilir.

## Biçime göre kurulum

| Biçim | Kullanılabilirlik | Kurulum |
| --- | --- | --- |
| RED R3D (`.r3d`) | Linux x86-64 Flatpak, Apple Silicon macOS uygulaması, Windows x86-64 derlemesi | **Ayarlar → Entegrasyonlar → Özgür Olmayan Kodekler** bölümünü açın, üretici lisans sözleşmesini inceleyin, bağdaştırıcı ve çalışma zamanı kitaplıklarını indirin ve yeni klipler için kod çözmeyi açın. |
| Blackmagic RAW (`.braw`) ve özel derlemeler | Kaynaktan derleme | Çalışanı ve üretici bağdaştırıcılarını üretici SDK'larıyla derleyin, ardından `SHRIMPLY_BRAW_WORKER` veya `SHRIMPLY_RED_WORKER` değişkenini çalışan yürütülebilir dosyasına yönlendirin. SDK sürümleri ve derleme bayrakları için [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) sayfasına bakın. |

Üretici SDK ve çalışma zamanı lisans koşulları için
[Lisanslar](../../licenses.md#nonfree-sdk-and-codec-terms) bölümüne bakın.
