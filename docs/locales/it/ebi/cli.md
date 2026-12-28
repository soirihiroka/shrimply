# CLI

Il [programma di installazione della CLI desktop](../editor/cli.md) aggiunge sia `ebi` che
`shrimply`. Esegui gli strumenti Ebi direttamente con `ebi` oppure tramite `shrimply ebi`.
Anche il binario autonomo `ebi` supporta questi strumenti.

```console
$ shrimply ebi check scene.ebi
$ shrimply ebi watch scene.ebi --output preview.png
$ shrimply ebi render scene.ebi --time 500ms --output frame.png
$ shrimply ebi render deck.ebi --page 2 --output slide-02.png
$ shrimply ebi pages deck.ebi --output slides/
$ shrimply ebi video scene.ebi --output animation.mp4
```

## Script e sessioni interattive

`ebi run FILE` stampa il valore dell'espressione finale o di un'istruzione `return`
esplicita. Un punto di ingresso senza risultato stampa `()`. Usa `ebi run -` per lo standard
input oppure `--json` per ottenere un risultato strutturato.

```console
$ printf 'let price = 12\nprice * 3\n' | ebi run -
36
$ ebi repl
```

Al prompt di Ebi, inserisci espressioni o definisci funzioni.

```ebi-repl
> let price = 12
> fn triple(value: Number): Number {
...     return value * 3
... }
> triple(price)
36
```

Nel REPL, premi Tab per completare nomi, membri e argomenti denominati di Ebi.
Usa i tasti freccia per modificare la riga o richiamare la cronologia della sessione. I blocchi
e le chiamate aperti continuano al prompt `...`. Ctrl-C cancella l'input corrente, `.reset`
azzera le definizioni della sessione e Ctrl-D o `.exit` chiude la sessione.
Le importazioni e le risorse vengono risolte dalla directory corrente per stdin e il REPL,
e dalla directory dello script per `ebi run FILE`. Entrambi i sottocomandi funzionano anche
sotto `shrimply ebi`.

## Sottocomandi

* `lint`: analizza sintatticamente ed esegue il controllo dei tipi sul file di ingresso e sulle relative importazioni, segnalando avvisi statici sulle prestazioni senza caricare risorse di dati né costruire fotogrammi.
* `check`: valuta completamente i valori, convalida i contratti visivi e forza i controlli di geometria nativa.
* `fmt FILE`: stampa il codice sorgente formattato in modo canonico senza valutarlo. Usa
  `--check` per uscire con codice 1 se sono necessarie modifiche, `--write` per aggiornare sul posto
  in modo atomico, oppure `-` per stdin. Flag di layout: `--indent-width 2`,
  `--line-width 80`, `--tabs`. Combina `lint`/`check --check-format`
  con `--deny-warnings` per imporre la formattazione (codice `F101`).
* `duration`: calcola la durata esatta della sequenza senza eseguire il rendering. Riporta
  `forever` (con il prefisso finito) per animazioni indefinite esplicite.
* `inspect`: esporta in formato JSON le dipendenze del sorgente, gli input riflessi, i tipi
  e i simboli risolti, il layout temporale, le prove di verifica e la diagnostica.
* `render` / `pages` / `video` / `watch`: esegue il rendering di un singolo fotogramma (`--time`, `--frame` o `--page` in base 1), esegue il rendering di ogni pagina della presentazione in una directory di output (`pages --output DIR`), esporta video H.264 MP4 o monitora le modifiche al filesystem rieseguendo il rendering automaticamente. L'esportazione video richiede una `--duration` finita per le scene indefinite.
* `profile`: misura i passaggi di preparazione e dei fotogrammi a freddo/caldo senza
  rasterizzare né codificare PNG.

L'installazione desktop invia i fotogrammi GPU al codificatore H.264 della piattaforma
con `ebi video` o `shrimply ebi video`. L'eseguibile autonomo compilato separatamente
accetta `--ffmpeg PATH` e trasmette lo streaming RGBA all'eseguibile
FFmpeg selezionato.

## Sovrascrittura degli input riflessi

Passa valori JSON tipizzati agli input `reflect(...)` con `--set`. Salva questo esempio come `scene.ebi`.

```ebi
let seconds = reflect(2)
wait(seconds * 1s)
```

```console
$ shrimply ebi check scene.ebi --set scene.ebi::seconds=4
```

## Valori predefiniti, flag e codici di uscita

* Valori predefiniti: `1920×1080`, `30` FPS e `96` DPI (sovrascrivibili con
  `--width`, `--height`, `--fps`, `--dpi`).
* `--progress` emette l'avanzamento JSON locale alla fase su stderr senza alterare
  stdout.
* `--warn-operations N` e `--warn-prepare-ms N` regolano le soglie di avviso
  (non i limiti di esecuzione).
* Stato di uscita: `0` per successo, `1` per errori di convalida/valutazione o
  avvisi rifiutati da `--deny-warnings`, `2` per argomenti non validi.
