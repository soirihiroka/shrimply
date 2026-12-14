# Ebi Presenter

Sonlu bir 2B slayt destesini doğrudan `ebi-presenter deck.ebi` ile açın.

* Oynatma açılışta başlar ve ilk `page()` durağında duraklar.
* <kbd>Sağ</kbd>, <kbd>Page Down</kbd> veya <kbd>Boşluk</kbd> bir sonraki durağa ilerler.
* <kbd>Sol</kbd> veya <kbd>Page Up</kbd> bir önceki durağa geri atlar (veya bir geçiş
  sırasında son ulaşılan durağa döner).
* <kbd>F11</kbd> tam ekranı açıp kapatır; <kbd>Escape</kbd> tam ekrandan çıkar.

Oynatmanın duraklaması gereken her yerde dış animasyon dizisine `page()` yerleştirin.
Sunucu ayrıca son `page()` durağından sonraki herhangi bir animasyonun sonunda da
durur. Normal Ebi işleme `page()` çağrısını sıfır süreli olarak ele alır. Zamanlı
beklemeler için `wait(duration)` kullanın. Katmanlar sayfalar arasında kalıcıdır; bu
nedenle ilerlerken önceki öğeleri gizleyin veya animasyonla dışarı çıkarın.

```ebi
let first = <Text font_size={64pt}>First page</Text>
first
page()
first.shift([-120%, 0%], duration=0s)
let second = <Text font_size={64pt}>Second page</Text>
second
page()
second.shift([-120%, 0%], duration=300ms)
let third = <Text font_size={64pt}>Third page</Text>
third
page()
```

## Yayın arşivleri

`ebi-presenter-v` ile başlayan etiketler GitHub Releases üzerinde yayın arşivleri
yayımlar:

* **Linux (x86_64)** Vulkan ve Wayland veya X11 ile Ubuntu 26.04'ü hedefler.
* **macOS (Apple Silicon)**: `lib/` içinde yerel kütüphaneler içerir; bu dizini
  çalıştırılabilir dosyanın yanında tutun.
