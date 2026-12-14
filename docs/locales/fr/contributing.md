# Contribuer

Lisez les [conditions de contribution](https://github.com/soirihiroka/shrimply/blob/main/CONTRIBUTING.md)
avant de soumettre une modification.

## Documentation

La documentation utilise la version de Bun figée dans `docs/package.json`. Installez Rust
via rustup et installez Clang pour le terrain de jeu Ebi. La compilation installe
la cible WebAssembly de Rust et télécharge l’interface en ligne de commande wasm-bindgen figée si
nécessaire sous Linux et macOS.

Depuis la racine du dépôt, récupérez les icônes utilisées par la documentation.

```console
$ git submodule update --init external/adwaita-icon-theme external/icon-development-kit
```

Depuis `docs/`, exécutez `bun install --frozen-lockfile` et `bun run dev` pour
l’aperçu en direct. Depuis la racine du dépôt, `make docs-check` valide les
liens et les ancres et génère `docs/build/`.

Pour Cloudflare Pages, utilisez la racine du dépôt, `make docs` comme commande
de compilation et `docs/build` comme répertoire de sortie.
