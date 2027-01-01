# Manim

Shrimply può inserire una scena di [3b1b Manim](https://github.com/3b1b/manim)
sulla sequenza. La scena viene renderizzata alle dimensioni dell'area di lavoro
e alla frequenza fotogrammi del progetto, con sfondo trasparente.

I file Manim richiedono l'approvazione prima di essere eseguiti. Consulta
[Attendibilità delle sorgenti](../integrations.md#source-trust).

Le scene Manim funzionano solo nei progetti desktop locali e non sono compatibili con i progetti condivisi di [Project Server](../../servers/project-server.md) o con l'[editor web](../web.md). Poiché Manim esegue Python direttamente su file locali e può importare moduli fratelli o risorse esterne, esegui il rendering delle scene Manim in file multimediali prima di aggiungerle a un progetto condiviso.

## Creare una scena

Shrimply utilizza una versione fissata di ManimGL. Su Windows e Flatpak, la
prima volta che apri una scena Manim, Shrimply scarica l'ambiente Manim e lo
memorizza nella cache per l'uso offline. Windows utilizza `uv` dalla variabile
d'ambiente `UV` o dal tuo `PATH` quando disponibile. In caso contrario,
Shrimply scarica e verifica `uv.exe` e lo conserva in `%LOCALAPPDATA%\Shrimply\uv`.

I file di scena importano `manimlib` e definiscono almeno una sottoclasse di `Scene`.

```python
from manimlib import *


class HelloShrimply(Scene):
    def construct(self):
        square = Square()
        circle = Circle()
        circle.set_fill(BLUE, opacity=0.5)

        self.play(ShowCreation(square))
        self.wait()
        self.play(ReplacementTransform(square, circle))
        self.wait()
```

Le chiamate `play` e `wait` della scena ne determinano la durata. Shrimply
aggiorna l'elemento sulla sequenza a tale durata dopo il caricamento della
scena. Una scena senza chiamate `play` o `wait` diventa un singolo fermo immagine.

## Importare e modificare una scena

Importa il file `.py` su una traccia video tramite **Importa media…**, oppure
trascinalo sulla sequenza. Seleziona l'elemento per aprire i suoi controlli Manim
nell'ispettore.

Se il file definisce più classi di scena, scegline una con il controllo
**Scena**. La modifica della scena cancella i valori dei parametri della scena
selezionata in precedenza. **Anti-aliasing** smussa i bordi e richiede più
tempo.

Dopo aver modificato il sorgente Python, fai clic sul pulsante di ricaricamento
nell'ispettore Manim per ricostruire la scena e aggiornare l'elenco delle scene
e i parametri. Gli errori Python appaiono nello stesso ispettore.

## Esporre i parametri nell'ispettore

`shrimply_manim` trasforma i valori Python in controlli dell'ispettore. Ogni
chiamata restituisce il valore impostato in Shrimply, oppure il valore
predefinito se non è stato impostato. Shrimply fornisce `shrimply_manim` durante
il caricamento della scena. Non fa parte di Manim upstream.

Chiama le funzioni all'interno di `construct` in modo che ogni scena esponga
solo i propri controlli:

```python
from fractions import Fraction

from manimlib import *
from shrimply_manim import use_color, use_fraction, use_float, use_option


class ReflectedScene(Scene):
    def construct(self):
        radius = use_float(
            1.0,
            min=0.25,
            max=3.0,
            step=0.25,
            key="radius",
            label="Radius",
        )
        color = use_color("blue3", key="color", label="Color")
        entrance = use_option(
            ["Draw", "Fade"],
            key="entrance",
            label="Entrance",
        )
        hold = use_fraction(
            Fraction(1, 2),
            key="hold",
            label="Hold time",
        )

        circle = Circle(radius=radius)
        circle.set_fill(color, opacity=0.5)
        if entrance == "Draw":
            self.play(ShowCreation(circle))
        else:
            self.play(FadeIn(circle))
        self.wait(hold)
```

### Controlli disponibili

| Funzione | Controllo nell'ispettore | Opzioni utili |
| --- | --- | --- |
| `use_int(default=0)` | Campo intero | `min`, `max` e `step` positivo |
| `use_float(default=0.0)` | Campo decimale | `min`, `max` e `step` positivo |
| `use_fraction(default=Fraction(0))` | Campo decimale esatto | Da usare per durate e altri valori che devono rimanere esatti |
| `use_color(default="blue3")` | Selettore colore | Un valore `#RRGGBB` o un colore Adwaita da `blue1` a `blue5`, e analogamente per green, yellow, orange, red, purple, brown, light e dark |
| `use_option(options, default=None)` | Menu di scelta | Una sequenza non vuota di stringhe univoche; la prima è il valore predefinito quando `default` è omesso |
| `use_bool(default=False)` | Interruttore | `True` o `False` |
| `use_string(default="")` | Campo di testo su una riga | Qualsiasi stringa |

Ogni funzione accetta anche gli argomenti solo nominali `key` e `label`.
`label` è il nome mostrato nell'ispettore. `key` è l'identificativo stabile
usato per salvare il valore nel progetto.

### Linee guida per i parametri

* Dai a ogni parametro un `key` esplicito e univoco. Una chiave generata segue
  l'ordine delle chiamate, quindi aggiungere o spostare un parametro può
  associare un valore salvato al controllo sbagliato.
* Mantieni le chiamate incondizionate e in un ordine stabile, in modo che
  l'ispettore rimanga invariato quando cambia un altro parametro.
* Considera il tipo di una chiave come fisso. Se il tipo cambia, scegli una
  nuova chiave o reimposta il parametro nell'ispettore.
* Un parametro a livello di modulo, incluso uno in un modulo gemello importato
  dalla scena, viene mostrato in ogni scena del file. I valori specifici di una
  scena appartengono a `construct`.
