# Quickstart

Save as `hello.ebi`:

```ebi-demo
let title = <Label font_size={48pt}>Hello, Ebi</Label>
title.fade_in()
wait(1s)
title.fade_out()
```

Unassigned top-level animations run in order. Drag the file onto a Shrimply
video track; saving changes updates the preview.

To render from the terminal:

```console
$ shrimply ebi check hello.ebi
$ shrimply ebi video hello.ebi --output hello.mp4
```

Output defaults to 1920×1080, 30 FPS and 96 DPI. See [Ebi Command-Line Tools](cli.md) for preview,
watch and export options.

To edit the text in Shrimply's inspector, replace the first line with:

```ebi
let title = <Label>{reflect("Hello, Ebi", label="Title")}</Label>
```

Next: [Layout and animation](layout-and-animation.md) for composition; [Language Reference](language.md) for values,
signals and types.
