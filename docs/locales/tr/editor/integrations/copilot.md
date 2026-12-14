# GitHub Copilot

Shrimply, klip denetçisinin **Kod** sekmesinde [özellik ifadelerini](../../ebi/expressions.md) ve `.ebi` dosyalarını düzenlerken GitHub Copilot satır içi önerilerini gösterebilir.

## Kurulum

1. **Ayarlar → Entegrasyonlar → GitHub Copilot** bölümünü açın.
2. **Yükle** düğmesini görüyorsanız, bağımsız [GitHub Copilot dil sunucusunu](https://github.com/github/copilot-language-server-release#readme) npm üzerinden indirmek için seçin. Shrimply indirmeyi doğrular ve kullanıcı hesabınız için yükler. Shrimply `PATH` üzerinde `copilot-language-server` dosyasını zaten buluyorsa bu adımı atlayabilirsiniz.
3. **Giriş Yap** seçeneğini seçin ve açılan GitHub sayfasında Shrimply'de gösterilen cihaz kodunu girin.

Yükleyici; x64 ve ARM64 mimarilerinde Linux, macOS ve Windows'u destekler. Node.js, npm veya Bun yüklü olmadan çalışır.

Shrimply, sonraki başlatmalarda kayıtlı oturumu otomatik olarak geri yükler.

## Satır içi öneriler

Oturumunuz açık kalırken önerileri açmak veya kapatmak için **GitHub Copilot** altındaki **Satır İçi Öneriler** anahtarını kullanın. Etkinleştirildiğinde Shrimply, etkin ifadeyi ve ilgili Ebi başvuru metnini veya etkin Ebi dosyasının kaynak kodunu GitHub Copilot ile paylaşır.

Öneriler satırın sonunda görünür:

- **Tab** — öneriyi kabul et
- **Esc** — öneriyi kapat
- **Ctrl+Shift+Space** — elle öneri iste
