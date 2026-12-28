# Presenter

L’anteprima web di Ebi apre automaticamente le animazioni di durata finita con pause `page()` come presentazioni. Usa le frecce per cambiare pagina e l’icona con i quattro angoli per attivare o disattivare lo schermo intero.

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

```ebi-scene
scenes/presenter.ebi
```

Dalla CLI, esegui il rendering di un singolo passaggio con `ebi render deck.ebi --page 1 --output slide.png`, oppure esporta ogni pagina in un solo passaggio con `ebi pages deck.ebi --output slides/`.
