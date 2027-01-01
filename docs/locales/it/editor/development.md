# Sviluppo dell'editor

La compilazione di Shrimply dai sorgenti richiede almeno **70 GB** di spazio
libero su disco (**oltre 200 GB consigliati**). Esegui tutte le attività di
compilazione e verifica Rust tramite il `Makefile` principale.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` compila e avvia Shrimply, registrando i log in
`target/shrimply-dev.log`.

## Nix

Richiede Nix 2.27+ su Linux x86-64 e utilizza la
[cache binaria CUDA di NixOS](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Esegui `nix develop --accept-flake-config` per avviare una shell di sviluppo
interattiva.

## Build web

Richiede il target `wasm32-unknown-unknown`, Clang, Emscripten, Bun, `uv` e la
versione della CLI `wasm-bindgen` fissata in `Cargo.lock`:

```console
$ git submodule update --init --recursive
$ make dev-nori-web
```

`make nori-web` compila il sito statico in `target/nori-web/site` (servilo
tramite HTTPS o `localhost`; consulta [Web](web.md) per archiviazione e uso nel
browser) e `make nori-web-check` verifica il target del browser.

## Sovrascritture degli strumenti, verifiche e Docker

- **Slang:** Scaricato automaticamente durante la compilazione; imposta
  `SLANG_LIBRARY_DIR` e `SLANG_INCLUDE_DIR` per usare un'installazione locale.
- **Strumenti SPIR-V:** Imposta `SPIRV_OPT` e `SPIRV_VAL` quando si trovano
  fuori da `PATH`.
- **FFmpeg:** `make linux-ffmpeg` compila la revisione fissata in
  `external/ffmpeg`.

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` salta i controlli Python e della documentazione su macOS.

## Automazione della finestra e sovrascritture del tema

Avvia una build di debug con `SHRIMPLY_NORI_INSPECT=1` (passa un percorso di
progetto per aprire una finestra dell'editor) e invia comandi JSON delimitati da
newline su stdin (`wait_for`, `snapshot`, `click`, `move`, `drag`, `scroll`,
`press`, `type`, `screenshot`, `close`); le risposte arrivano su stdout abbinate
tramite `id`:

```json
{"id":0,"method":"wait_for","selector":"preview","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":3,"method":"screenshot","crop":"preview","path":"/tmp/nori-preview.png"}
{"id":4,"method":"screenshot","crop":[16,48,280,120],"path":"/tmp/nori-detail.png"}
{"id":5,"method":"click","target":"button.project-menu"}
{"id":6,"method":"close"}
```

Attendi la risposta `wait_for` prima di inviare comandi che dipendono dalla disponibilità dell'editor. Ometti `crop` per catturare l'intero fotogramma. Per catturarne una parte, usa un ID nodo da `snapshot` (come `preview`, `inspector` o `timeline`) o i suoi limiti `[x, y, width, height]` in coordinate finestra logiche. Ika cattura i pixel compositi, inclusa qualsiasi UI sovrapposta. Nori tiene conto dell'inset della finestra e della scala del display, arrotonda verso l'esterno a pixel interi e ritaglia al fotogramma. La risposta include i pixel fisici `origin`, `width` e `height`. Un ritaglio vuoto o completamente fuori schermo restituisce un errore senza scrivere alcun file.

| Variabile d'ambiente | Esempio | Effetto |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Sovrascrive lo stile della finestra (`liquid-glass` su macOS, `material-expressive` su Android, `adwaita` altrove). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Sovrascrive il colore principale del tema (e il seed di Material Expressive). |

## Licenze

Shrimply è distribuito sotto la GNU General Public License, versione 3 o
successive. Consulta [Licenze](../licenses.md) per i termini relativi agli SDK
GPU non liberi, al formato RAW delle fotocamere, a FDK AAC e ai pesi dei modelli.
