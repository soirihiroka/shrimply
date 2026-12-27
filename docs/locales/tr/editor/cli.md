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

Her iki komut da `--project` seçeneğine iletebileceğiniz veya `SHRIMPLY_PROJECT` üzerinden ayarlayabileceğiniz bir `target` döndürür (yerel bir `.shrimp` yolu veya `SERVER_URL#PROJECT_UUID`). Klip hedefini tekrarlamaktan kaçınmak için `SHRIMPLY_CLIP` değişkenini `clips list` çıktısından bir klip UUID'sine ayarlayın. Açık bayraklar ortam varsayılanlarını geçersiz kılar.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

## Bir projeyi işleme

Düzenleyiciyi açmadan bir `.shrimp` projesini işleyin (etkin bir oturum varsa işleme, o oturumun geçerli anlık görüntüsünü kullanır):

```console
$ shrimply render --project project.shrimp -o video.mp4
$ shrimply render --help
```

Önce [harici zaman çizelgelerini](interchange.md) içe aktarın ve düzenleyicide `.shrimp` olarak kaydedin. Blender ve Manim kaynakları **Ayarlar → Güvenilir Kaynaklar** bölümünde önceden onaylanmış olmalıdır.

## Oynatma karşılaştırması

- `shrimply player performance --project project.shrimp`, açık bir düzenleyici oturumundan kayan ortalama/P95/P99 zamanlamalarını (nanosaniye cinsinden) okur.
- `shrimply player benchmark --project project.shrimp --frames 120`, yerel önizleme işçisi üzerinde başsız soğuk ve sıcak geçişler çalıştırır; aktarım hızını, gecikmeleri ve aşama başına profillemeyi raporlar.
