# Quickstart

```ebi-demo-open
bg(Color("#151922"))
let title = <Label font_size={42pt} fill="blue2">Hello, Ebi</Label>
<Animation>{title}</Animation>
title.scale_to(1.2, duration=900ms, ease="smootherstep")
title.scale_to(1, duration=900ms, ease="smootherstep")
```

Change the text or the scale and select **Run**. Save the source as `hello.ebi` and drag it onto a Shrimply video track, or render it from the terminal.

```console
$ shrimply ebi check hello.ebi
$ shrimply ebi video hello.ebi --output hello.mp4
```

To set the title from Shrimply's inspector, put `reflect("Hello, Ebi", label="Title")` in braces inside the `Label`.

Next, learn [expressions and types](language.md) or browse the [components](components.md).
