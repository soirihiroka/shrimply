# Bundled SVG catalogs

The archives contain sorted rows of name, variant, and upstream SVG artwork, separated by tabs. Ika loads each catalog on its first lookup.

- [Microsoft Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons) uses the same artwork as the pinned [Microsoft SVG release 1.1.347](https://registry.npmjs.org/@fluentui/svg-icons/-/svg-icons-1.1.347.tgz) under the [MIT license](Fluent-LICENSE).
- [Google Material Symbols](https://github.com/google/material-design-icons) uses the optimized SVG artwork from [svg-400 0.50.0](https://registry.npmjs.org/@material-symbols/svg-400/-/svg-400-0.50.0.tgz) under the [Apache 2.0 license](Material-LICENSE).

Run `python3 import.py fluent.tgz material.tgz` with the pinned release archives to regenerate the catalogs. Fluent uses the closest available size to 24 px for each monochrome variant. Material uses weight 400 and optical size 48 with the outlined, rounded, and sharp variants in both fill states.

[`panel-bottom-symbolic.svg`](../../../../../assets/icons/panel-bottom-symbolic.svg) is the unmodified [GNOME libpanel 1.10.4 artwork](https://gitlab.gnome.org/GNOME/libpanel/-/blob/1.10.4/data/icons/hicolor/scalable/actions/panel-bottom-symbolic.svg), distributed under the [GNU Lesser General Public License v3](Libpanel-LICENSE).
