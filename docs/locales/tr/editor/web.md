# Web (Deneysel)

Web düzenleyicisi deneyseldir ve gerçek çalışmalar için önerilmez. Gerçek projeler için yerel derlemeyi kullanın.

## Gereksinimler

- WebGPU, WebCodecs ve donanım hızlandırmanın etkin olduğu bir masaüstü tarayıcısı (Chrome veya Edge gibi).

## Tarayıcıda açın

Hiçbir şey yüklemeden Shrimply'yi tarayıcınızda denemek için [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) (Tumbleweed) veya [dev.shrimply.pages.dev/editor](https://dev.shrimply.pages.dev/editor/) (Dev) adresini açın.

Çoklu GPU'lu bir sistemde ayrık veya tümleşik bir GPU'yu tercih etmek için **Ayarlar → Performans** bölümünü açın, WebGPU güç tercihini (Yüksek performans, Tarayıcı varsayılanı veya Düşük güç) değiştirin ve sekmeyi yeniden yükleyin.

## Projeleri kaydetme

- **Bu tarayıcı** (varsayılan), projeleri mevcut tarayıcı profilinizde tutarak sonraki ziyaretlerinizde yeniden açabilmenizi sağlar. Site verilerini temizlemek tarayıcıda kaydedilen projeleri kaldırır.
- **Yerel dosya**, yerel dosya erişimini destekleyen tarayıcılarda disk üzerindeki bir `.shrimp` dosyasını okur ve yazar.
- **Proje Sunucusu**, **Ayarlar → Sunucular → Proje Sunucuları** bölümünden bir [Proje Sunucusuna](../servers/project-server.md) bağlandığında paylaşılan projeleri açar.

Diske `.shrimp` yedek kopyası indirmek için **Farklı Kaydet** seçeneğini kullanın ve tarayıcı veya makine değiştirirseniz yeniden bağlayabilmek için kaynak medya dosyalarınızı saklayın.

## Yalnızca masaüstüne özel özellikler

- Harici süreç araçları ([Blender](integrations/blender.md), [Manim](integrations/manim.md), [Özgür Olmayan Kodekler](integrations/nonfree-codecs.md), [GitHub Copilot](integrations/copilot.md), [CLI](cli.md) ve **Sessizlikleri Kaldır**) masaüstü kurulumu gerektirir.
- Tarayıcı WebCodecs video kodlayıcıları saydam video izlerini dışa aktarmaz (saydamlık için GIF veya APNG kullanın ya da masaüstünde dışa aktarın).
