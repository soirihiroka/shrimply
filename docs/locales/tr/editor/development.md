# Düzenleyici Geliştirme

Shrimply'yi kaynaktan derlemek en az **70 GB** boş disk alanı gerektirir (**200 GB+ önerilir**). Tüm Rust komutları kök dizindeki `Makefile` üzerinden çalıştırılır.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` Shrimply'yi derleyip başlatır ve `target/shrimply-dev.log` dosyasına günlük yazar.

## Nix

Nix 2.27+ (x86_64 Linux) gerektirir ve [NixOS CUDA ikili önbelleğini](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache) kullanır:

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Bir geliştirme kabuğu için `nix develop --accept-flake-config` çalıştırın.

## Web derlemesi

`wasm32-unknown-unknown` hedefini, Clang, Emscripten, Bun, `uv` ve `Cargo.lock` ile eşleşen bir `wasm-bindgen` CLI'sini gerektirir:

```console
$ make dev-nori-web
```

`make nori-web` statik siteyi `target/nori-web/site` içine derler (WebGPU ve File System Access etkin Chromium'da HTTPS veya loopback üzerinden sunun). `make nori-web-check` tarayıcı hedefini denetler.

## Araç geçersiz kılmaları

- **Slang**: derleme sırasında indirilir; yerel bir kopya kullanmak için `SLANG_LIBRARY_DIR` ve `SLANG_INCLUDE_DIR` değişkenlerini ayarlayın.
- **SPIR-V araçları**: `PATH` dışındaysa `SPIRV_OPT` ve `SPIRV_VAL` değişkenlerini ayarlayın.
- **FFmpeg**: `make linux-ffmpeg` sabitlenmiş FFmpeg sürümünü `external/ffmpeg` içinden derler.

## Kontroller ve Docker

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check`, macOS'ta Python ve dokümantasyon kontrollerini atlar.

## Pencere otomasyonu ve tema geçersiz kılmaları

`SHRIMPLY_NORI_INSPECT=1` ile bir hata ayıklama derlemesi çalıştırın (bir düzenleyici penceresi açmak için bir proje yolu geçin) ve stdin üzerinden satır sonuyla ayrılmış JSON istekleri gönderin (`wait_for`, `snapshot`, `click`, `move`, `drag`, `scroll`, `press`, `type`, `screenshot`, `close`); yanıtlar stdout üzerinde `id` ile eşleştirilmiş olarak gelir.

```json
{"id":0,"method":"wait_for","selector":"button.project-menu","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":4,"method":"close"}
```

İsteğe bağlı ortam değişkenleri başlatma sırasında kayıtlı görünümü geçersiz kılar:

| Değişken | Örnek | Etki |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Pencere stilini geçersiz kılar (macOS'ta `liquid-glass`, Android'de `material-expressive`, diğerlerinde `adwaita`). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Tema vurgu rengini (ve Material Expressive tohumunu) geçersiz kılar. |

## Lisanslama

Shrimply, GNU General Public License sürüm 3 veya sonraki sürümleri altında lisanslanmıştır. Özgür olmayan GPU SDK, kamera RAW ve FDK AAC koşulları için [Lisanslar](../licenses.md#nonfree-sdk-and-codec-terms) sayfasına; kamera RAW işçisi kurulumu için [Özgür Olmayan Kodekler](integrations/nonfree-codecs.md) sayfasına bakın.
