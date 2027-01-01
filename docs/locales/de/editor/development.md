# Editor-Entwicklung

Das Erstellen von Shrimply aus dem Quellcode erfordert mindestens **70 GB**
freien Speicherplatz (**200 GB+ empfohlen**). Führe alle Rust-Build- und
Prüfaufgaben über das `Makefile` im Wurzelverzeichnis aus.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` erstellt und startet Shrimply und protokolliert nach
`target/shrimply-dev.log`.

## Nix

Erfordert Nix 2.27+ unter x86-64 Linux und verwendet den
[NixOS-CUDA-Binärcache](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Führe `nix develop --accept-flake-config` für eine interaktive Entwicklungsshell
aus.

## Web-Build

Erfordert das Target `wasm32-unknown-unknown`, Clang, Emscripten, Bun, `uv` und
die in `Cargo.lock` festgelegte `wasm-bindgen`-CLI-Version:

```console
$ git submodule update --init --recursive
$ make dev-nori-web
```

`make nori-web` erstellt die statische Website in `target/nori-web/site` (über
HTTPS oder `localhost` ausliefern; siehe [Web](web.md) zu Browserspeicher und
Nutzung), und `make nori-web-check` prüft das Browser-Target.

## Tool-Überschreibungen, Prüfungen und Docker

- **Slang:** Wird während des Builds automatisch heruntergeladen; setze
  `SLANG_LIBRARY_DIR` und `SLANG_INCLUDE_DIR`, um eine lokale Installation zu
  verwenden.
- **SPIR-V-Tools:** Setze `SPIRV_OPT` und `SPIRV_VAL`, wenn sie außerhalb von
  `PATH` liegen.
- **FFmpeg:** `make linux-ffmpeg` erstellt den festgelegten Checkout unter
  `external/ffmpeg`.

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` überspringt unter macOS Python- und Dokumentationsprüfungen.

## Fensterautomatisierung und Theme-Überschreibungen

Starte einen Debug-Build mit `SHRIMPLY_NORI_INSPECT=1` (übergib einen
Projektpfad, um ein Editorfenster zu öffnen) und sende durch Zeilenumbrüche
getrennte JSON-Befehle über stdin (`wait_for`, `snapshot`, `click`, `move`,
`drag`, `scroll`, `press`, `type`, `screenshot`, `close`); Antworten treffen auf
stdout ein und sind über `id` zugeordnet:

```json
{"id":0,"method":"wait_for","selector":"preview","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":3,"method":"screenshot","crop":"preview","path":"/tmp/nori-preview.png"}
{"id":4,"method":"screenshot","crop":[16,48,280,120],"path":"/tmp/nori-detail.png"}
{"id":5,"method":"click","target":"button.project-menu"}
{"id":6,"method":"close"}
```

Warte auf die `wait_for`-Antwort, bevor du Befehle sendest, die einen bereiten Editor voraussetzen. Lasse `crop` weg, um den gesamten Frame aufzunehmen. Um einen Ausschnitt aufzunehmen, verwende eine Knoten-ID aus `snapshot` (wie `preview`, `inspector` oder `timeline`) oder deren `[x, y, width, height]`-Grenzen in logischen Fensterkoordinaten. Ika erfasst die zusammengesetzten Pixel einschließlich überlappender UI. Nori berücksichtigt Fenster-Inset und Anzeigeskalierung, rundet nach außen auf ganze Pixel und beschneidet auf den Frame. Die Antwort enthält die physischen Pixelwerte `origin`, `width` und `height`. Ein leerer oder vollständig außerhalb des Bildschirms liegender Ausschnitt gibt einen Fehler zurück, ohne eine Datei zu schreiben.

| Umgebungsvariable | Beispiel | Wirkung |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Überschreibt den Fensterstil (`liquid-glass` unter macOS, `material-expressive` unter Android, sonst `adwaita`). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Überschreibt die Theme-Akzentfarbe (und den Material-Expressive-Seed). |

## Lizenzierung

Shrimply steht unter der GNU General Public License, Version 3 oder neuer. Siehe
[Lizenzen](../licenses.md) für die Bedingungen zu unfreien GPU-SDKs, Kamera-RAW,
FDK AAC und Modellgewichten.
