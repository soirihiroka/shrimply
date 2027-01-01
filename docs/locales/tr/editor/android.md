# Android

## Gereksinimler

- **İşletim Sistemi:** Android 13 veya sonraki sürümler.
- **Donanım:** Vulkan 1.1 ve Android Vulkan donanım özellik düzeyi 1 destekli 64-bit ARM (`arm64-v8a`) cihaz.
- **Paket yöneticisi:** [Obtainium](https://obtainium.imranr.dev) (otomatik güncellemeler için GitHub Releases'ı izler).

## Obtainium ile kurulum

1. Cihazınıza [Obtainium](https://obtainium.imranr.dev) yükleyin.
2. `main` dalından sürekli güncellenen derlemeleri yüklemek için [Shrimply Tumbleweed'i Obtainium'a Ekle](https://apps.obtainium.imranr.dev/redirect?r=obtainium://app/%7B%22id%22%3A%22dev.shrimply.app%22%2C%22url%22%3A%22https%3A%2F%2Fgithub.com%2Fsoirihiroka%2Fshrimply%22%2C%22author%22%3A%22soirihiroka%22%2C%22name%22%3A%22Shrimply%22%2C%22additionalSettings%22%3A%22%7B%5C%22includePrereleases%5C%22%3Afalse%2C%5C%22fallbackToOlderReleases%5C%22%3Atrue%2C%5C%22includeZips%5C%22%3Atrue%2C%5C%22apkFilterRegEx%5C%22%3A%5C%22shrimply-android-arm64%5C%22%2C%5C%22versionDetection%5C%22%3Afalse%2C%5C%22sortMethodChoice%5C%22%3A%5C%22date%5C%22%7D%22%7D) bağlantısını açın ve **Ekle** seçeneğine dokunun.
3. İsteğe bağlı olarak `dev` dalından aktif geliştirme derlemelerini yan yana (`dev.shrimply.app.dev`) yüklemek için [Shrimply Dev'i Obtainium'a Ekle](https://apps.obtainium.imranr.dev/redirect?r=obtainium://app/%7B%22id%22%3A%22dev.shrimply.app.dev%22%2C%22url%22%3A%22https%3A%2F%2Fgithub.com%2Fsoirihiroka%2Fshrimply%22%2C%22author%22%3A%22soirihiroka%22%2C%22name%22%3A%22Shrimply%20Dev%22%2C%22additionalSettings%22%3A%22%7B%5C%22includePrereleases%5C%22%3Atrue%2C%5C%22fallbackToOlderReleases%5C%22%3Atrue%2C%5C%22includeZips%5C%22%3Atrue%2C%5C%22apkFilterRegEx%5C%22%3A%5C%22shrimply-dev-android-arm64%5C%22%2C%5C%22versionDetection%5C%22%3Afalse%2C%5C%22sortMethodChoice%5C%22%3A%5C%22date%5C%22%7D%22%7D) bağlantısını açın.

### Elle APK

Alternatif olarak [GitHub Sürümleri](https://github.com/soirihiroka/shrimply/releases) sayfasından `shrimply-android-arm64.zip` (Tumbleweed) veya `shrimply-dev-android-arm64.zip` (Dev) dosyasını indirin, içindeki `.apk` dosyasını çıkarın ve doğrudan yükleyin.

## Dosyalar ve depolama

Bir kopyayı içe aktarmak için sistem belge seçicisi üzerinden medya açın.
Kaydedilen projeler ve dışa aktarılan çıktılar Android **Dosyalar** uygulamasında
görünür.
