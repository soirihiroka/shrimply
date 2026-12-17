# Text

`Text` rendert gestaltete, mehrzeilige Typografie, die am [Box-Layout](../layout.md) teilnimmt und animierte Inhaltsbearbeitungen, Schriftwechsel sowie sichtbare Eingabemarken unterstützt.

```ebi-demo-open
let sample = """
First   line.
Second line with several words.
AnExtraordinarilyLongWord
""".trim()

mut mode: "normal" | "pre-wrap" | "nowrap" | "pre-line" = "normal"
mut breaking: "normal" | "anywhere" = "normal"
mut panel_width = 300pt
let heading = <Text font_size={20pt} fill="blue2" position={[0pt,-90pt]}>{mode} · {breaking}</Text>
let panel = <Box width={panel_width} height={145pt} p-16 rounded-lg bg-card_bg_dark
    white_space={mode} overflow_wrap={breaking} overflow-x-hidden
    x_align={Align.Center} y_align={Align.Center}>
    <Text font_size={18pt} text={sample} />
</Box>
panel
heading

let resize = <Animation flow="sequence">
    {animate(panel_width, to=185pt, duration=1.4s, ease="smootherstep")}
    {animate(panel_width, to=300pt, duration=1.4s, ease="smootherstep")}
</Animation>

<Animation>
    {resize.repeat(3)}
    <Animation flow="sequence">
        {wait(800ms)}
        {animate(mode, to="pre-wrap", duration=0s)}
        {wait(1.6s)}
        {animate(breaking, to="anywhere", duration=0s)}
        {wait(1.2s)}
        {animate(mode, to="nowrap", duration=0s)}
        {wait(1.3s)}
        {animate(mode, to="pre-line", duration=0s)}
        {wait(1.5s)}
        {animate(mode, to="normal", duration=0s)}
        {animate(breaking, to="normal", duration=0s)}
    </Animation>
</Animation>
```


## Umbruch und Leerraum

`Text` verwendet standardmäßig `whitespace-normal` (während [Code](../code.md) standardmäßig `whitespace-pre` nutzt). Wende ein Utility direkt auf `Text` an, erbe es von einer umschließenden `Box` oder binde `white_space={mode}` für dynamische Wechsel:

| Utility | Leerzeichen und Tabulatoren | Explizite Zeilenumbrüche | Umbruch am Box-Rand |
| --- | --- | --- | --- |
| `whitespace-normal` | Zusammenfassen | Zusammenfassen | Ja |
| `whitespace-pre-wrap` | Beibehalten | Beibehalten | Ja |
| `whitespace-pre-line` | Zusammenfassen | Beibehalten | Ja |
| `whitespace-nowrap` | Zusammenfassen | Zusammenfassen | Nein |
| `whitespace-pre` | Beibehalten | Beibehalten | Nein |

Füge `wrap-anywhere` oder `wrap-break-word` (`overflow_wrap`) hinzu, um lange Tokens umzubrechen, die eine feste Breite überschreiten, und `overflow-x-hidden`, um horizontalen Überlauf abzuschneiden.

## Schriftarten und Schriftstärken

- `Font(["Bricolage Grotesque", "sans-serif"])` gibt eine geordnete Fallback-Liste aus installierten, mitgelieferten oder entfernten Google Fonts oder einen relativen Pfad zu einer Schriftdatei an. `Text` verwendet standardmäßig `Font(["sans-serif"])`; [Code](../code.md) verwendet standardmäßig `Font(["monospace"])`.
- Setze `font_size={24pt}` (oder `text-sm`, `text-base`, `text-lg`, `text-xl`, `title`) und `font_weight={650}` (`1` bis `1000`, Standard `400`; variable Schriftarten interpolieren Zwischenstärken stufenlos).
- Setze `fill="light1"`, `text-blue2` oder einen [linearen Verlauf](../graphics.md#linear-gradients).

## Textbearbeitung und Cursor

Verwende `.edit(...)`, um die Zeichenkette oder `Font` eines `Text`-Elements auf der Zeitleiste zu ersetzen, und füge `TextCursor`-Werte hinzu, um eine oder mehrere 1-basierte `(row, column)`-Eingabemarken anzuzeigen:

```ebi-demo-open
let line = <Text font_size={28pt} font_weight={650} fill="light1"
    x_align={Align.Center} y_align={Align.Center}>Draft cut</Text>
line
wait(450ms)
line.edit("Draft timeline", animation="type", duration=650ms)
wait(450ms)
line.edit("Final timeline", animation="morph", duration=650ms)
wait(500ms)
```

```ebi-signature
text.edit(
    text?: String,
    font?: Font,
    animation: "morph" | "type" = "morph",
    duration: Duration = 0s,
    ease: Easing = "spring"
): Animation

TextCursor(
    row: Number,
    column: Number,
    shape: "bar" | "block" = "bar",
    color?: Color,
    width?: Length,
    radius?: Length
): TextCursor
```

- `"type"` behält das gemeinsame Präfix bei, löscht rückwärts bis zum ersten Unterschied und tippt die neuen Zeichen ein.
- `"morph"` verschiebt bestehende Zeichen an ihre neuen Positionen und blendet hinzugefügte und entfernte Zeichen ein bzw. aus.
- Rufe `line.edit(font=new_font)` ohne `text` auf, um Schriftarten direkt auszutauschen (oder binde `font={sig_font}`, wenn der Text selbst von einem Signal gesteuert wird).
- Übergib `cursors=[TextCursor(1, 1, shape="block", color=Color("#62a0ea66"))]` an `Text` oder [Code](../code.md) (`"bar"` markiert eine Einfügemarke; `"block"` überdeckt die Zeichenzelle).
