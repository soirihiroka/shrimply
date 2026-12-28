# Presenter

Ebi web önizlemesi, `page()` durakları içeren sonlu süreli animasyonları otomatik olarak sunum biçiminde açar. Sayfaları değiştirmek için okları, tam ekrana geçmek veya tam ekrandan çıkmak için dört köşeli simgeyi kullanın.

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

```ebi-scene
scenes/presenter.ebi
```

CLI'dan `ebi render deck.ebi --page 1 --output slide.png` ile tek bir durak işleyin veya `ebi pages deck.ebi --output slides/` ile tek geçişte her sayfayı dışa aktarın.
