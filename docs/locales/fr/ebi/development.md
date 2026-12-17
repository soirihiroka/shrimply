# Développement d’Ebi

Depuis la racine du dépôt, initialisez les sous-modules d’icônes puis compilez ou vérifiez l’espace de travail Ebi :

```console
$ git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
$ make -C editor/crates/ebi build
$ make ebi-check
```

Pour compiler le lecteur navigateur WebAssembly dans `editor/crates/ebi/target/web`, installez la cible `wasm32-unknown-unknown`, Clang, Bun et la version de `wasm-bindgen` épinglée dans `Cargo.lock`, puis exécutez `make -C editor/crates/ebi web`.

## Ressources graphiques et polices incluses

Ebi inclut des catalogues d’icônes et des polices mathématiques tiers sous leurs licences open source respectives :

- **Microsoft Fluent UI System Icons** (MIT) : [Licence Fluent UI System Icons](../_ebi/Fluent-LICENSE)
- **Google Material Symbols** (Apache 2.0) : [Licence Material Symbols](../_ebi/Material-LICENSE)
- **RaTeX** (MIT) et les **polices mathématiques KaTeX** (SIL Open Font License 1.1) : voir [THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
