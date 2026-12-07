# Elements

Elements are the visual building blocks of an Ebi scene (`Element`). You can
instantiate them with [XML tag syntax](syntax.md#xml-tag-syntax) or regular
function calls, compose them inside a `Box`, bind attributes to
[variables and signals](variables.md), and schedule motion with
[Animation](animation.md).

- [Box and Layout](elements/box.md) — flex containers, sizing, alignment, surface materials, and scrolling
- [Text](elements/text.md) — styled text, wrapping rules, fonts, and weights
- [Shapes and Icons](elements/shapes.md) — `Line`, `Polyline`, `Polygon`, and bundled vector `Icon` sets
- [Image and Video](elements/media.md) — `<Image>`, `<Video>`, and per-layer GPU `Effect`s
- [Code](code.md) — syntax-highlighted source blocks with diffs, selections, and scope folding
- [Tex](elements/tex.md) — RaTeX/KaTeX math typesetting and fragment animation
- [Charts](elements/charts.md) — 2D/3D axes, curves, scatter plots, distributions, and flow/vector fields
- [Scene3D](elements/scene-3d.md) — 3D solids, meshes, transforms, and cameras
