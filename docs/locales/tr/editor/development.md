# Düzenleyici Geliştirme

Shrimply'yi kaynaktan derlemek en az **70 GB** boş disk alanı gerektirir
(**200 GB+ önerilir**). Tüm Rust derleme ve kontrol görevlerini kök dizindeki
`Makefile` üzerinden çalıştırın.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` Shrimply'yi derleyip başlatır ve `target/shrimply-dev.log` dosyasına
günlük yazar.

## Nix

x86-64 Linux üzerinde Nix 2.27+ gerektirir ve
[NixOS CUDA ikili önbelleğini](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache)
kullanır:

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Etkileşimli bir geliştirme kabuğu için `nix develop --accept-flake-config`
çalıştırın.

## Web derlemesi

`wasm32-unknown-unknown` hedefini, Clang, Emscripten, Bun, `uv` ve
`Cargo.lock` içinde sabitlenen `wasm-bindgen` CLI sürümünü gerektirir:

```console
$ git submodule update --init --recursive
$ make dev-nori-web
```

`make nori-web` statik siteyi `target/nori-web/site` dizinine derler (HTTPS veya
`localhost` üzerinden sunun; tarayıcı depolaması ve kullanımı için
[Web](web.md) sayfasına bakın) ve `make nori-web-check` tarayıcı hedefini
kontrol eder.

## Araç geçersiz kılmaları, kontroller ve Docker

- **Slang:** Derleme sırasında otomatik olarak indirilir; yerel bir kurulum
  kullanmak için `SLANG_LIBRARY_DIR` ve `SLANG_INCLUDE_DIR` değişkenlerini
  ayarlayın.
- **SPIR-V araçları:** `PATH` dışındayken `SPIRV_OPT` ve `SPIRV_VAL`
  değişkenlerini ayarlayın.
- **FFmpeg:** `make linux-ffmpeg`, `external/ffmpeg` altındaki sabitlenmiş
  sürümü derler.

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check`, macOS'ta Python ve belge kontrollerini atlar.

## Pencere otomasyonu ve tema geçersiz kılmaları

Bir hata ayıklama derlemesini `SHRIMPLY_NORI_INSPECT=1` ile başlatın (düzenleyici
penceresi açmak için bir proje yolu geçin) ve stdin üzerinden satır sonuyla
ayrılmış JSON komutları gönderin (`wait_for`, `snapshot`, `click`, `move`,
`drag`, `scroll`, `press`, `type`, `screenshot`, `close`); yanıtlar stdout
üzerinde `id` ile eşleştirilmiş olarak gelir:

```json
{"id":0,"method":"wait_for","selector":"preview","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":3,"method":"screenshot","crop":"preview","path":"/tmp/nori-preview.png"}
{"id":4,"method":"screenshot","crop":[16,48,280,120],"path":"/tmp/nori-detail.png"}
{"id":5,"method":"click","target":"button.project-menu"}
{"id":6,"method":"close"}
```

Düzenleyicinin hazır olmasına bağlı komutları vermeden önce `wait_for` yanıtını bekleyin. Tüm kareyi yakalamak için `crop` parametresini atlayın. Bir kısmını yakalamak için `snapshot` çıktısından bir düğüm kimliği (örneğin `preview`, `inspector` veya `timeline`) ya da mantıksal pencere koordinatlarındaki `[x, y, width, height]` sınırlarını kullanın. Ika, çakışan herhangi bir kullanıcı arayüzü de dâhil olmak üzere birleştirilmiş pikselleri yakalar. Nori, pencere iç boşluğunu ve ekran ölçeğini hesaba katar, dışa doğru tam piksellere yuvarlar ve kareye kırpar. Yanıt, fiziksel piksel cinsinden `origin`, `width` ve `height` değerlerini içerir. Boş veya tamamen ekran dışı bir kırpma, dosya yazmadan bir hata döndürür.

| Ortam değişkeni | Örnek | Etki |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Pencere stilini geçersiz kılar (macOS'ta `liquid-glass`, Android'de `material-expressive`, diğerlerinde `adwaita`). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Tema vurgu rengini (ve Material Expressive tohumunu) geçersiz kılar. |

## Lisanslama

Shrimply, GNU General Public License sürüm 3 veya sonraki sürümleri altında
lisanslanmıştır. Özgür olmayan GPU SDK, kamera RAW, FDK AAC ve model ağırlığı
koşulları için [Lisanslar](../licenses.md) sayfasına bakın.
