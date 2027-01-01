# Développement de l’éditeur

La compilation de Shrimply depuis les sources nécessite au moins **70 Go**
d’espace disque disponible (**200 Go ou plus recommandés**). Exécutez toutes les
tâches de compilation et de vérification Rust via le `Makefile` racine.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` compile et lance Shrimply, en enregistrant les journaux dans
`target/shrimply-dev.log`.

## Nix

Nécessite Nix 2.27+ sur Linux x86-64 et utilise le
[cache binaire CUDA de NixOS](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache) :

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Exécutez `nix develop --accept-flake-config` pour ouvrir un shell de
développement interactif.

## Compilation Web

Nécessite la cible `wasm32-unknown-unknown`, Clang, Emscripten, Bun, `uv` et la
version de la CLI `wasm-bindgen` épinglée dans `Cargo.lock` :

```console
$ git submodule update --init --recursive
$ make dev-nori-web
```

`make nori-web` compile le site statique dans `target/nori-web/site` (servez-le
en HTTPS ou sur `localhost` ; consultez [Web](web.md) pour le stockage et
l’utilisation dans le navigateur), et `make nori-web-check` vérifie la cible
navigateur.

## Remplacement des outils, vérifications et Docker

- **Slang :** Téléchargé automatiquement lors de la compilation ; définissez
  `SLANG_LIBRARY_DIR` et `SLANG_INCLUDE_DIR` pour utiliser une installation
  locale.
- **Outils SPIR-V :** Définissez `SPIRV_OPT` et `SPIRV_VAL` lorsqu’ils sont en
  dehors du `PATH`.
- **FFmpeg :** `make linux-ffmpeg` compile le dépôt épinglé sous
  `external/ffmpeg`.

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` ignore les vérifications Python et de documentation sur macOS.

## Automatisation des fenêtres et surcharge de thème

Lancez une compilation de débogage avec `SHRIMPLY_NORI_INSPECT=1` (passez un
chemin de projet pour ouvrir une fenêtre d’éditeur) et envoyez des commandes
JSON délimitées par des sauts de ligne sur stdin (`wait_for`, `snapshot`,
`click`, `move`, `drag`, `scroll`, `press`, `type`, `screenshot`, `close`) ; les
réponses arrivent sur stdout associées par `id` :

```json
{"id":0,"method":"wait_for","selector":"preview","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":3,"method":"screenshot","crop":"preview","path":"/tmp/nori-preview.png"}
{"id":4,"method":"screenshot","crop":[16,48,280,120],"path":"/tmp/nori-detail.png"}
{"id":5,"method":"click","target":"button.project-menu"}
{"id":6,"method":"close"}
```

Attendez la réponse de `wait_for` avant d'exécuter des commandes qui dépendent de la disponibilité de l'éditeur. Omettez `crop` pour capturer l'image entière. Pour n'en capturer qu'une partie, utilisez un ID de nœud issu de `snapshot` (tel que `preview`, `inspector` ou `timeline`) ou ses limites `[x, y, width, height]` en coordonnées logiques de fenêtre. Ika capture les pixels composites, y compris tout élément d'interface superposé. Nori tient compte de la marge intérieure de la fenêtre et de l'échelle d'affichage, arrondit vers l'extérieur aux pixels entiers et découpe selon le cadre. La réponse inclut `origin`, `width` et `height` en pixels physiques. Un recadrage vide ou entièrement hors écran renvoie une erreur sans écrire de fichier.

| Variable d’environnement | Exemple | Effet |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Remplace le style de fenêtre (`liquid-glass` sur macOS, `material-expressive` sur Android, `adwaita` ailleurs). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Remplace la couleur d’accentuation du thème (et la couleur source Material Expressive). |

## Licences

Shrimply est distribué sous licence GNU General Public License, version 3 ou
ultérieure. Consultez [Licences](../licenses.md) pour les conditions relatives
aux SDK GPU non libres, au format RAW des appareils photo, à FDK AAC et aux
poids de modèles.
