# Text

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

Das Feld wird abwechselnd schmaler und breiter, während sich die Umbruchregeln ändern. Achte auf die Leerzeichen nach *First*, den Zeilenumbruch vor *Second* und die Stelle, an der das lange Wort umbrochen wird.

Dreifache Anführungszeichen behalten Zeilenumbrüche und Leerzeichen bei. Rufe `.trim()` auf, um Leerraum an beiden Enden der Zeichenkette zu entfernen. Verwende `r"""`, wenn geschweifte Klammern als wörtlicher Text behandelt werden sollen.

## Umbruchregel wählen

`Text` beginnt mit `whitespace-normal`. Wende eine Hilfsklasse auf den Text oder seine übergeordnete `Box` an oder binde `white_space={mode}`, um die Regel während einer Animation zu ändern.

| Hilfsklasse | Leerzeichen und Tabulatoren | Explizite Zeilenumbrüche | Umbruch am Box-Rand |
| --- | --- | --- | --- |
| `whitespace-normal` | Zusammenfassen | Zusammenfassen | Ja |
| `whitespace-pre-wrap` | Beibehalten | Beibehalten | Ja |
| `whitespace-pre-line` | Zusammenfassen | Beibehalten | Ja |
| `whitespace-nowrap` | Zusammenfassen | Zusammenfassen | Nein |
| `whitespace-pre` | Beibehalten | Beibehalten | Nein |

Verwende `wrap-anywhere` oder `wrap-break-word`, um ein langes Wort umzubrechen, das über eine feste Breite hinausragen würde. Um den Überlauf abzuschneiden, verwende `overflow-x-hidden`. [Code](../code.md) verwendet standardmäßig `whitespace-pre` und behält die Zeilennummern des Quelltexts bei, wenn eine Zeile umbrochen wird.

## Schriftart wählen

Setze `font_size={24pt}` und `font={Font(["sans-serif"])}`, um eine Schriftfamilie und Schriftgröße auszuwählen.

Setze `font_weight={650}` für kräftigeren Text. Die Schriftstärke reicht von 1 bis 1000 und beträgt standardmäßig 400. Variable Schriftarten können Stärken zwischen ihren benannten Schnitten verwenden.
