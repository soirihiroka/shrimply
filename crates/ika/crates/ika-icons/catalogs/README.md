# Bundled SVG catalogs

The archives contain sorted rows of name, variant, and upstream SVG artwork, separated by tabs. Ika loads each catalog on its first lookup.

- [Microsoft Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons) uses the same artwork as the pinned [Microsoft SVG release 1.1.347](https://registry.npmjs.org/@fluentui/svg-icons/-/svg-icons-1.1.347.tgz) under the [MIT license](Fluent-LICENSE).
- [Google Material Symbols](https://github.com/google/material-design-icons) uses the optimized SVG artwork from [svg-400 0.50.0](https://registry.npmjs.org/@material-symbols/svg-400/-/svg-400-0.50.0.tgz) under the [Apache 2.0 license](Material-LICENSE).

Run `python3 import.py fluent.tgz material.tgz` with the pinned release archives to regenerate the catalogs. Fluent uses the closest available size to 24 px for each monochrome variant. Material uses weight 400 and optical size 48 with the outlined, rounded, and sharp variants in both fill states.
