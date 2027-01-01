# CLI

[Masaüstü CLI yükleyicisi](../editor/cli.md) hem `ebi` hem de
`shrimply` komutlarını ekler. Ebi araçlarını doğrudan `ebi` ile veya `shrimply ebi` üzerinden çalıştırın.
Tek başına çalışan `ebi` ikili dosyası da bu araçları destekler.

```console
$ shrimply ebi check scene.ebi
$ shrimply ebi watch scene.ebi --output preview.png
$ shrimply ebi render scene.ebi --time 500ms --output frame.png
$ shrimply ebi render deck.ebi --page 2 --output slide-02.png
$ shrimply ebi pages deck.ebi --output slides/
$ shrimply ebi video scene.ebi --output animation.mp4
```

## Betikler ve etkileşimli oturumlar

`ebi run FILE` son ifadenin veya açık bir `return` deyiminin değerini
yazdırır. Sonuç döndürmeyen bir giriş `()` yazdırır. Standart giriş için `ebi run -`
veya yapılandırılmış bir sonuç için `--json` kullanın.

```console
$ printf 'let price = 12\nprice * 3\n' | ebi run -
36
$ ebi repl
```

Ebi isteminde ifadeler girin veya işlevler tanımlayın.

```ebi-repl
> let price = 12
> fn triple(value: Number): Number {
...     return value * 3
... }
> triple(price)
36
```

REPL içinde Ebi adlarını, üyeleri ve adlandırılmış argümanları tamamlamak için Tab tuşuna basın.
Satırı düzenlemek veya oturum geçmişini geri çağırmak için ok tuşlarını kullanın. Açık bloklar ve
çağrılar `...` isteminde devam eder. Ctrl-C geçerli girişi temizler, `.reset`
oturumun tanımlarını temizler ve Ctrl-D veya `.exit` oturumu kapatır.
İçe aktarmalar ve varlıklar stdin ile REPL için geçerli dizinden,
`ebi run FILE` için ise betik dizininden çözümlenir. Her iki alt komut da
`shrimply ebi` altında çalışır.

## Alt komutlar

* `lint`: giriş dosyasını ve içe aktarmalarını ayrıştırır ve tür denetiminden geçirir;
  veri varlıklarını yüklemeden veya kare oluşturmadan statik performans uyarılarını raporlar.
* `check`: değerleri tam olarak değerlendirir, görsel sözleşmeleri doğrular ve
  yerel geometri denetimlerini zorlar.
* `fmt FILE`: kaynak kodu değerlendirmeden kurallı biçimlendirilmiş halini yazdırır. Değişiklik gerekiyorsa
  1 çıkış koduyla çıkmak için `--check`, yerinde atomik güncelleme için `--write`
  veya stdin için `-` kullanın. Yerleşim bayrakları: `--indent-width 2`,
  `--line-width 80`, `--tabs`. Biçimlendirmeyi zorunlu kılmak için `lint`/`check --check-format`
  ile `--deny-warnings` bayrağını birleştirin (kod `F101`).
* `duration`: işleme yapmadan kesin zaman çizelgesi süresini hesaplar. Açıkça belirsiz süreli
  animasyonlar için `forever` (sonlu ön ekle birlikte) raporlar.
* `inspect`: kaynak bağımlılıklarını, yansıtılan girişleri, çözümlenen türleri
  ve sembolleri, zamansal yerleşimi, doğrulama kanıtlarını ve tanılamaları JSON olarak dışa aktarır.
* `render` / `pages` / `video` / `watch`: tek bir kare işleyin (`--time`, `--frame` veya 1 tabanlı `--page`), her sunum sayfasını bir çıktı dizinine işleyin (`pages --output DIR`), H.264 MP4 video dışa aktarın veya dosya sistemi değişikliklerini izleyip otomatik olarak yeniden işleyin. Video dışa aktarımı, süresiz sahneler için sonlu bir `--duration` gerektirir.
* `profile`: PNG rasterleştirmesi veya kodlaması yapmadan hazırlık ve
  soğuk/sıcak kare geçişlerini ölçer.

Masaüstü kurulumu, `ebi video` veya `shrimply ebi video` ile GPU karelerini
platformun H.264 kodlayıcısına gönderir. Ayrı olarak derlenen
tek başına yürütülebilir dosya `--ffmpeg PATH` kabul eder ve RGBA akışını
seçilen FFmpeg yürütülebilir dosyasına iletir.

## Yansıtılan giriş geçersiz kılmaları

`--set` ile `reflect(...)` girişlerine türlendirilmiş JSON değerleri geçirin. Bu örneği `scene.ebi` olarak kaydedin.

```ebi
let seconds = reflect(2)
wait(seconds * 1s)
```

```console
$ shrimply ebi check scene.ebi --set scene.ebi::seconds=4
```

## Varsayılanlar, bayraklar ve çıkış kodları

* Varsayılanlar: `1920×1080`, `30` FPS ve `96` DPI (`--width`, `--height`,
  `--fps`, `--dpi` ile geçersiz kılın).
* `--progress`, stdout'u değiştirmeden stderr üzerinde aşamaya özgü JSON ilerleme bilgisi
  yayar.
* `--warn-operations N` ve `--warn-prepare-ms N` uyarı eşiklerini ayarlar
  (yürütme sınırlarını değil).
* Çıkış durumu: başarı için `0`, doğrulama/değerlendirme hataları veya
  `--deny-warnings` tarafından reddedilen uyarılar için `1`, geçersiz argümanlar için `2`.
