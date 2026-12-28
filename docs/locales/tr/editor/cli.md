# CLI

Masaüstünde, `shrimply` ve `ebi` komutlarını `PATH` ortam değişkeninize eklemek için **Ayarlar → Entegrasyonlar → Komut Satırı** altında **Kur** seçeneğini seçin (ardından terminalinizi yeniden açın). `ebi` bağlantısı, [Ebi CLI](../ebi/cli.md) aracını aynı yürütülebilir dosya üzerinden çalıştırır.

## Komut bulma

```console
$ shrimply --help
$ shrimply cli search "trim a clip"
$ shrimply clips trim --help
$ shrimply schema clips trim
```

Bir proje seçmek için `--project PATH` ve desteklenen düzenlemelerin önizlemesini görmek için `--dry-run` kullanın.

## Projeler ve etkin oturumlar

```console
$ shrimply project list --server http://localhost:27486 --query "Demo"
$ shrimply project sessions list
```

Her iki komut da `--project` parametresine geçebileceğiniz veya `SHRIMPLY_PROJECT` üzerinden ayarlayabileceğiniz bir `target` döndürür (yerel bir `.shrimplydb` yolu veya `SERVER_URL#PROJECT_UUID`). Klip hedefini tekrarlamaktan kaçınmak için `SHRIMPLY_CLIP` değişkenini `clips list` komutundan alınan bir klip UUID'sine ayarlayın. Açık bayraklar ortam varsayılanlarını geçersiz kılar.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

Yeni bir masaüstü projesi için kullanılmayan bir veritabanı yolu seçin. Yeni bir kopya içe aktarmak için mevcut bir `.shrimp` anlık görüntüsünü açın. Anlık görüntünün yanında kullanılmayan bir dosya adı kullanmak için `--destination` parametresini atlayın.

```console
$ shrimply --project demo.shrimplydb project create --name Demo
$ shrimply --project demo.shrimplydb project export --destination demo.shrimp
$ shrimply --project demo.shrimp project open --destination review.shrimplydb
$ shrimply --project review.shrimplydb project history list --grouped
$ shrimply --project review.shrimplydb project history checkout --revision 0
```

Bu geçişi düzenlemek için döndürülen `target` değerini sonraki `--project` argümanı olarak kullanın. Yalın bir veritabanı yolu varsayılan dalı izler. Yerel ve paylaşılan projeler aynı [geçmiş komutlarını](../servers/project-server.md#cli-version-history) kullanır.

## Bir projeyi işleme

Düzenleyiciyi açmadan bir `.shrimplydb` projesini işleyin (etkin bir oturum varsa işleme, onun geçerli anlık görüntüsünü kullanır):

```console
$ shrimply render --project project.shrimplydb -o video.mp4
$ shrimply render --help
```

Önce düzenleyicide [harici zaman çizelgelerini](interchange.md) içe aktarın ve `.shrimplydb` olarak kaydedin. Blender ve Manim kaynakları **Ayarlar → Güvenilir Kaynaklar** altında önceden onaylanmış olmalıdır.

## Oynatma karşılaştırması

- `shrimply player performance --project project.shrimplydb` açık bir düzenleyici oturumundan hareketli ortalama/P95/P99 zamanlamalarını (nanosaniye cinsinden) okur.
- `shrimply player benchmark --project project.shrimplydb --frames 120` yalnızca önizleme çalışanını ölçer. İşlem hacmini, gecikmeleri ve aşama başına profillemeyi raporlar. İşlem hacmi geçişlerinden önce proje kare hızında bir ilk oynatma ve bir tekrar için `--replays 1` ekleyin. Çalışanın önizleme sınırlarını ayarlamak için `--preview-extent '[1280,720]'` kullanın.
- `shrimply player benchmark --project project.shrimplydb --editor --frames 120 --replays 1` ayrı bir düzenleyici penceresi açar, ilk 120 kareyi iki kez oynatır, ardından pencereyi kapatır ve sonucu raporlar. Düzenleyici kendi gerçek önizleme boyutunu kullanır.

Her iki kıyaslama modu da kayıtlı projeyi okur. Oynatmayı başlatmadan isteği doğrulamak için `--dry-run`, belirli bir içerik revizyonu gerektirmek için `--if-revision REVISION` kullanın.

Kıyaslama penceresini görünür tutun ve oynatma kontrollerini ile pencere boyutunu değiştirmeyin. Düzenleyici modu yerel bir veritabanı veya paylaşılan bir proje gerektirir. Düzenleyici her zamanki ses, zaman çizelgesi ve önizleme ayarlarıyla oynatır. Bir çalıştırma, istenen önizleme sınırlarını piksel cinsinden ve sunulan her görüntünün doku boyutlarını raporlar. Sınırsız önizleme işlemenin kapsamı null değerindedir.

`presentations` içindeki her girdi zamanlanmış bir proje karesine karşılık gelir. Oynatma başlangıcına göre istek, çalışan tamamlanma ve pencere sunum sürelerini kaydeder. Sunum, düzenleyicinin pencere arabelleğini birleştiriciye gönderdiği anlamına gelir. Bu, fiziksel ekran taramasını ölçmez.

- `latency_ns`, alt sınır olarak gerçek istek süresiyle birlikte oynatma saatindeki zamanlanmış kare sınırından sunuma kadar olan süreyi ölçer.
- `missed_frames` geç kalan, atlanan ve sunulmayan kareleri içerir. `max_consecutive_misses` en uzun kesintisiz kaçırma serisini verir.
- `p95_ns` tüm geçişi sıralar. Eksik bir sunum, ölçülen her gecikmeden sonra sıralanır. Bu durum 95. yüzdeliği eksik kareler arasına koyarsa sonuç null olur.
- `p95_delivery_interval_ns` art arda sunulan görüntüler arasındaki boşlukları ölçer. `profile` içindeki zamanlama satırları yalnızca en son örnekleri kapsar.
