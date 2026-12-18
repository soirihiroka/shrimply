# Ebi Presenter

Nell’anteprima web di Ebi scegli **Present** per avviare una presentazione di durata finita. Usa **Fullscreen** per lo schermo intero e **Done** per tornare alla linea temporale.

* La riproduzione si avvia all'apertura e si mette in pausa alla prima fermata `page()`.
* <kbd>Destra</kbd>, <kbd>Pag Giù</kbd> o <kbd>Spazio</kbd> avanzano alla fermata successiva.
* <kbd>Sinistra</kbd> o <kbd>Pag Su</kbd> tornano alla fermata precedente (oppure ritornano
  all'ultima fermata raggiunta durante una transizione).
* <kbd>F11</kbd> attiva o disattiva lo schermo intero; <kbd>Esc</kbd> esce dallo schermo intero.

Posiziona `page()` nella sequenza di animazione esterna ovunque la riproduzione debba
mettersi in pausa. Il presentatore si ferma anche al termine di qualsiasi animazione dopo l'ultimo
`page()`. Il rendering ordinario di Ebi tratta `page()` come durata nulla. Usa
`wait(duration)` per le pause temporizzate. I livelli persistono tra una pagina e l'altra, quindi nascondi o
anima in uscita gli elementi precedenti quando avanzi.

```ebi-demo-open
let first = <Text font_size={64pt}>First page</Text>
first
page()
first.shift([-120%, 0%], duration=0s)
let second = <Text font_size={64pt}>Second page</Text>
second
page()
second.shift([-120%, 0%], duration=300ms)
let third = <Text font_size={64pt}>Third page</Text>
third
page()
```
