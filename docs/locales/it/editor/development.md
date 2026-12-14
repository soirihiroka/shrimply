# Sviluppo dell'editor

La compilazione di Shrimply dai sorgenti richiede almeno **70 GB** di spazio libero su disco (**oltre 200 GB consigliati**). Tutti i comandi Rust vengono eseguiti tramite il `Makefile` principale.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` compila e avvia Shrimply registrando i log in `target/shrimply-dev.log`.

## Nix

Richiede Nix 2.27+ (Linux x86_64) e utilizza la [cache binaria CUDA di NixOS](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Esegui `nix develop --accept-flake-config` per avviare una shell di sviluppo.

## Build web

Richiede il target `wasm32-unknown-unknown`, Clang, Emscripten, Bun, `uv` e una CLI `wasm-bindgen` corrispondente a `Cargo.lock`:

```console
$ make dev-nori-web
```

`make nori-web` compila il sito statico in `target/nori-web/site` (servilo tramite HTTPS o loopback in Chromium con WebGPU e File System Access abilitati). `make nori-web-check` verifica il target del browser.

## Sovrascritture degli strumenti

- **Slang**: scaricato durante la compilazione; imposta `SLANG_LIBRARY_DIR` e `SLANG_INCLUDE_DIR` per usare una copia locale.
- **Strumenti SPIR-V**: imposta `SPIRV_OPT` e `SPIRV_VAL` se non si trovano nel `PATH`.
- **FFmpeg**: `make linux-ffmpeg` compila la versione fissata di FFmpeg da `external/ffmpeg`.

## Verifiche e Docker

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` salta i controlli Python e della documentazione su macOS.

## Automazione della finestra e sovrascritture del tema

Esegui una build di debug con `SHRIMPLY_NORI_INSPECT=1` (passa il percorso di un progetto per aprire una finestra dell'editor) e invia richieste JSON delimitate da newline su stdin (`wait_for`, `snapshot`, `click`, `move`, `drag`, `scroll`, `press`, `type`, `screenshot`, `close`); le risposte arrivano su stdout abbinate tramite `id`.

```json
{"id":0,"method":"wait_for","selector":"button.project-menu","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":4,"method":"close"}
```

Variabili d'ambiente opzionali sovrascrivono l'aspetto salvato all'avvio:

| Variabile | Esempio | Effetto |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Sovrascrive lo stile della finestra (`liquid-glass` su macOS, `material-expressive` su Android, `adwaita` altrove). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Sovrascrive il colore principale del tema (e il seed di Material Expressive). |

## Licenze

Shrimply è distribuito sotto la GNU General Public License, versione 3 o successive. Per i termini relativi agli SDK GPU non liberi, al formato RAW delle fotocamere e a FDK AAC, consulta [Licenze](../licenses.md#nonfree-sdk-and-codec-terms); per la configurazione del worker RAW delle fotocamere, consulta [Codec non liberi](integrations/nonfree-codecs.md).
