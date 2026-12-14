# Editor-Entwicklung

Das Erstellen von Shrimply aus dem Quellcode erfordert mindestens **70 GB** freien Speicherplatz (**200 GB+ empfohlen**). Alle Rust-Befehle laufen über das `Makefile` im Wurzelverzeichnis.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` erstellt und startet Shrimply und schreibt Logs nach `target/shrimply-dev.log`.

## Nix

Erfordert Nix 2.27+ (x86_64 Linux) und verwendet den [NixOS-CUDA-Binärcache](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Führe `nix develop --accept-flake-config` für eine Entwicklungsshell aus.

## Web-Build

Erfordert das Target `wasm32-unknown-unknown`, Clang, Emscripten, Bun, `uv` und eine zu `Cargo.lock` passende `wasm-bindgen`-CLI:

```console
$ make dev-nori-web
```

`make nori-web` erstellt die statische Website in `target/nori-web/site` (über HTTPS oder Loopback in Chromium mit aktiviertem WebGPU und File System Access ausliefern). `make nori-web-check` prüft das Browser-Target.

## Tool-Überschreibungen

- **Slang**: wird während des Builds heruntergeladen; setze `SLANG_LIBRARY_DIR` und `SLANG_INCLUDE_DIR`, um eine lokale Kopie zu verwenden.
- **SPIR-V-Tools**: setze `SPIRV_OPT` und `SPIRV_VAL`, falls sie außerhalb von `PATH` liegen.
- **FFmpeg**: `make linux-ffmpeg` erstellt das gepinnte FFmpeg aus `external/ffmpeg`.

## Prüfungen und Docker

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` überspringt unter macOS Python- und Dokumentationsprüfungen.

## Fensterautomatisierung und Theme-Überschreibungen

Führe einen Debug-Build mit `SHRIMPLY_NORI_INSPECT=1` aus (übergib einen Projektpfad, um ein Editorfenster zu öffnen) und sende durch Zeilenumbrüche getrennte JSON-Anfragen über `stdin` (`wait_for`, `snapshot`, `click`, `move`, `drag`, `scroll`, `press`, `type`, `screenshot`, `close`); Antworten treffen auf `stdout` ein und sind über `id` zugeordnet.

```json
{"id":0,"method":"wait_for","selector":"button.project-menu","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":4,"method":"close"}
```

Optionale Umgebungsvariablen überschreiben beim Start das gespeicherte Erscheinungsbild:

| Variable | Beispiel | Wirkung |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Überschreibt den Fensterstil (`liquid-glass` unter macOS, `material-expressive` unter Android, sonst `adwaita`). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Überschreibt die Theme-Akzentfarbe (und den Material-Expressive-Seed). |

## Lizenzierung

Shrimply steht unter der GNU General Public License, Version 3 oder neuer. Bedingungen zu unfreien GPU-SDKs, Kamera-RAW und FDK AAC findest du unter [Lizenzen](../licenses.md#nonfree-sdk-and-codec-terms); Informationen zur Einrichtung des Kamera-RAW-Workers unter [Unfreie Codecs](integrations/nonfree-codecs.md).
