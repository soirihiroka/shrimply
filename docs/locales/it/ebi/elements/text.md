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

Il pannello continua a restringersi e allargarsi al variare delle regole di ritorno a capo. Osserva gli spazi dopo *First*, l'interruzione di riga prima di *Second* e il punto in cui si spezza la parola lunga.

Le virgolette triple mantengono le interruzioni di riga e gli spazi. Chiama `.trim()` per rimuovere gli spazi bianchi da entrambe le estremità della stringa. Usa `r"""` quando vuoi che le parentesi graffe siano trattate come testo letterale.

## Scegli una regola di ritorno a capo

`Text` parte con `whitespace-normal`. Applica una classe di utilità al testo o al `Box` genitore, oppure associa `white_space={mode}` per cambiare la regola durante un'animazione.

| Utility | Spazi e tabulazioni | Interruzioni di riga esplicite | A capo al bordo del riquadro |
| --- | --- | --- | --- |
| `whitespace-normal` | Comprimi | Comprimi | Sì |
| `whitespace-pre-wrap` | Mantieni | Mantieni | Sì |
| `whitespace-pre-line` | Comprimi | Mantieni | Sì |
| `whitespace-nowrap` | Comprimi | Comprimi | No |
| `whitespace-pre` | Mantieni | Mantieni | No |

Usa `wrap-anywhere` o `wrap-break-word` per spezzare una parola lunga che altrimenti supererebbe una larghezza fissa. Per ritagliare l'eccedenza, usa `overflow-x-hidden`. [Code](../code.md) usa `whitespace-pre` per impostazione predefinita e mantiene i numeri di riga del sorgente quando una riga va a capo.

## Scegli un font

Imposta `font_size={24pt}` e `font={Font(["sans-serif"])}` per selezionare una famiglia e una dimensione del font.

Imposta `font_weight={650}` per un testo più marcato. Lo spessore varia da 1 a 1000 e il valore predefinito è 400. I font variabili possono usare spessori intermedi tra gli stili predefiniti.
