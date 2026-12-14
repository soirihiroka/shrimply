# Entegrasyonlar

Shrimply; **Ayarlar → Entegrasyonlar** altında yapılandırılan harici
uygulamalar, kodekler ve geliştirici araçlarıyla entegre olur:

- **[Blender](integrations/blender.md)** — `.blend` sahnelerini doğrudan zaman çizelgesinde işleyin.
- **[Manim](integrations/manim.md)** — ManimGL Python sahnelerini çalıştırın ve parametreleri denetçide dışa açın.
- **[Özgür Olmayan Kodekler](integrations/nonfree-codecs.md)** — Blackmagic RAW (`.braw`) ve RED (`.r3d`) kliplerinin kodunu çözün.
- **[GitHub Copilot](integrations/copilot.md)** — Kod sekmesinde özellik ifadeleri ve bağımsız Ebi dosyaları için satır içi öneriler alın.
- **[CLI](cli.md)** — `shrimply` ve `ebi` komutlarını `PATH` yolunuza yükleyin.

## Kaynak güveni

Blender ve Manim dosyaları kullanıcı hesabınızla rastgele kod çalıştırabilir.
Shrimply, onaylamadığınız bir dosyayı incelemeden veya işlemeden önce size
sorar. Seçenekler şunlardır: **İptal**, **N dosyaya güven** ve
**N klasöre güven**.

- **N dosyaya güven**, tam olarak o yollarda yapılacak sonraki düzenlemeleri kapsar.
- **N klasöre güven**, yeni dosyalar da dahil olmak üzere o klasörlerin altındaki her şeyi kapsar.

Onaylar proje dosyasında değil **Ayarlar → Güvenilen Kaynaklar** bölümünde
saklanır. Bir dosyayı güvenilen bir yolun dışına taşımak istemi yeniden
tetikler.

Güven, söz konusu dosyanın içe aktardığı veya çalıştırdığı her şeyi kapsar—bu
bir korumalı alan değildir. Yalnızca denetlediğiniz veya yazarlarına
güvendiğiniz dosyaları onaylayın.

[Ebi](../ebi/quickstart.md) (`.ebi`) sahneleri, Ebi'nin sınırlandırılmış
derleyicisi içinde çalışır ve rastgele harici programlar çalıştırmaz.
