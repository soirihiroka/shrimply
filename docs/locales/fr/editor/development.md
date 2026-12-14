# Développement de l’éditeur

La compilation de Shrimply depuis les sources nécessite au moins **70 Go** d’espace disque disponible (**200 Go ou plus recommandés**). Toutes les commandes Rust passent par le `Makefile` racine.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` compile et lance Shrimply, et enregistre les journaux dans `target/shrimply-dev.log`.

## Nix

Nécessite Nix 2.27+ (Linux x86_64) et utilise le [cache binaire CUDA de NixOS](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache) :

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Exécutez `nix develop --accept-flake-config` pour ouvrir un shell de développement.

## Compilation Web

Nécessite la cible `wasm32-unknown-unknown`, Clang, Emscripten, Bun, `uv` et une CLI `wasm-bindgen` correspondant à `Cargo.lock` :

```console
$ make dev-nori-web
```

`make nori-web` compile le site statique dans `target/nori-web/site` (servez-le en HTTPS ou sur une adresse de bouclage dans Chromium avec WebGPU et File System Access activés). `make nori-web-check` vérifie la cible navigateur.

## Remplacement des outils

- **Slang** : téléchargé lors de la compilation ; définissez `SLANG_LIBRARY_DIR` et `SLANG_INCLUDE_DIR` pour utiliser une copie locale.
- **Outils SPIR-V** : définissez `SPIRV_OPT` et `SPIRV_VAL` s’ils sont en dehors du `PATH`.
- **FFmpeg** : `make linux-ffmpeg` compile la version épinglée de FFmpeg depuis `external/ffmpeg`.

## Vérifications et Docker

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` ignore les vérifications Python et de documentation sur macOS.

## Automatisation des fenêtres et surcharge de thème

Exécutez une compilation de débogage avec `SHRIMPLY_NORI_INSPECT=1` (passez un chemin de projet pour ouvrir une fenêtre d’éditeur) et envoyez des requêtes JSON délimitées par des sauts de ligne sur `stdin` (`wait_for`, `snapshot`, `click`, `move`, `drag`, `scroll`, `press`, `type`, `screenshot`, `close`) ; les réponses arrivent sur `stdout` associées par `id`.

```json
{"id":0,"method":"wait_for","selector":"button.project-menu","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":4,"method":"close"}
```

Des variables d’environnement facultatives permettent de remplacer l’apparence enregistrée au lancement :

| Variable | Exemple | Effet |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Remplace le style de fenêtre (`liquid-glass` sur macOS, `material-expressive` sur Android, `adwaita` ailleurs). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Remplace la couleur d’accentuation du thème (et la couleur source Material Expressive). |

## Licences

Shrimply est distribué sous licence GNU General Public License, version 3 ou ultérieure. Pour les conditions relatives aux SDK GPU non libres, au format RAW des appareils photo et à FDK AAC, voir [Licences](../licenses.md#nonfree-sdk-and-codec-terms) ; pour la configuration du processus de traitement RAW des appareils photo, voir [Codecs non libres](integrations/nonfree-codecs.md).
