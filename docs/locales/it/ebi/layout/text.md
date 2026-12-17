# Testo

`Text` renderizza tipografia multiriga con stile che partecipa al [layout Box](../layout.md) e supporta modifiche animate del contenuto, cambi di font e cursori visibili.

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


## Ritorno a capo e spazi bianchi

`Text` utilizza `whitespace-normal` per impostazione predefinita (mentre [Codice](../code.md) utilizza `whitespace-pre`). Applica un'utility direttamente a `Text`, ereditala da un `Box` contenitore oppure associa `white_space={mode}` per cambiare dinamicamente:

| Utility | Spazi e tabulazioni | Interruzioni di riga esplicite | A capo al bordo del riquadro |
| --- | --- | --- | --- |
| `whitespace-normal` | Comprimi | Comprimi | Sì |
| `whitespace-pre-wrap` | Mantieni | Mantieni | Sì |
| `whitespace-pre-line` | Comprimi | Mantieni | Sì |
| `whitespace-nowrap` | Comprimi | Comprimi | No |
| `whitespace-pre` | Mantieni | Mantieni | No |

Aggiungi `wrap-anywhere` o `wrap-break-word` (`overflow_wrap`) per spezzare token lunghi che superano una larghezza fissa e `overflow-x-hidden` per ritagliare l'overflow orizzontale.

## Font e spessori

- `Font(["Bricolage Grotesque", "sans-serif"])` specifica uno stack ordinato di fallback composto da font installati, inclusi o remoti di Google Fonts, oppure un percorso relativo a un file font. `Text` usa `Font(["sans-serif"])` per impostazione predefinita; [Codice](../code.md) usa `Font(["monospace"])`.
- Imposta `font_size={24pt}` (oppure `text-sm`, `text-base`, `text-lg`, `text-xl`, `title`) e `font_weight={650}` (da `1` a `1000`, predefinito `400`; i font variabili interpolano fluidamente gli spessori intermedi).
- Imposta `fill="light1"`, `text-blue2` o un [gradiente lineare](../graphics.md#linear-gradients).

## Modifica del testo e cursori

Usa `.edit(...)` per sostituire la stringa o il `Font` di un elemento `Text` sulla timeline e collega valori `TextCursor` per mostrare uno o più cursori `(row, column)` basati su 1:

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

- `"type"` conserva il prefisso comune, cancella all'indietro fino alla prima differenza e digita i nuovi caratteri.
- `"morph"` trasla i caratteri superstiti nelle nuove posizioni mentre applica la dissolvenza ai caratteri aggiunti e rimossi.
- Chiama `line.edit(font=new_font)` senza `text` per sostituire il font sul posto (oppure associa `font={sig_font}` quando il testo stesso è guidato da un segnale).
- Passa `cursors=[TextCursor(1, 1, shape="block", color=Color("#62a0ea66"))]` su `Text` o [Codice](../code.md) (`"bar"` indica un punto di inserimento; `"block"` copre la cella del carattere).
