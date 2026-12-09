# Ebi Development

From the repository root, build the native tools and check the Ebi workspace:

```console
$ make -C editor/crates/ebi build
$ make ebi-check
```

For WebAssembly build prerequisites, focused checks, and benchmarks, see
[Ebi Architecture](https://github.com/soirihiroka/shrimply/blob/main/editor/crates/ebi/ARCHITECTURE.md).

## Bundled artwork and fonts

Ebi bundles third-party icon catalogs and math fonts under their respective
open-source licenses:

- **Microsoft Fluent UI System Icons** (MIT) —
  [Fluent UI System Icons license](../_ebi/Fluent-LICENSE)
- **Google Material Symbols** (Apache 2.0) —
  [Material Symbols license](../_ebi/Material-LICENSE)
- **RaTeX** (MIT) and **KaTeX math fonts** (SIL Open Font License 1.1) — see
  [THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
