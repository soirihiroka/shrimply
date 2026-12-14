# Sintassi

## Istruzioni, blocchi e commenti

* I blocchi usano le parentesi graffe `{ ... }`. L'indentazione è puramente estetica.
* Termina un'istruzione con un punto e virgola o con un a capo dove il token successivo non può continuarla. Una nuova riga che inizia con `(` o `[` continua un'espressione di chiamata o di indicizzazione; usa un punto e virgola per iniziare lì un'istruzione separata.
* Mantieni il valore di ritorno sulla stessa riga di `return`, oppure apri una parentesi su quella riga per un valore su più righe. Un `return` senza valore produce `Unit`.
* I commenti iniziano con `#` al di fuori delle stringhe e continuano fino alla fine della riga (i colori esadecimali devono essere racchiusi tra virgolette: `Color("#3584e4")`). Righe consecutive con `#` o `##` sopra una funzione diventano la [documentazione della funzione](functions.md#function-documentation).
* Gli argomenti con nome e i valori dei record usano `=` (`wait(duration=1s)`, `{ field = value }`). I due punti dichiarano i tipi (`name: Type`) e separano le voci dei dizionari (`{"key": value}`).
* Nelle firme, `?` indica un argomento opzionale (`name?: String`).
* `"home" / "user"` unisce i segmenti di percorso usando le regole della piattaforma host (`"home/user"` su Unix, `home\user` su Windows).

## Condizionali

Usa `if ready { ... }` o `if (ready) { ... }` e concatena i rami con `else if`. Usa `ready ? 1 : 0` per scegliere un valore; viene eseguito solo il ramo selezionato. I condizionali annidati come `a ? 1 : b ? 2 : 3` si raggruppano come `a ? 1 : (b ? 2 : 3)`.

## Istruzioni match

Usa `match` per diramare su una stringa o su un valore enum. Ogni `case` ha un blocco e viene eseguito solo il blocco corrispondente. Le varianti enum associano i payload con `case Variant(binding) { ... }`. Usa un `case _` finale per tutti i valori rimanenti; per una `String` senza restrizioni, è richiesto un ramo di fallback.

```ebi-demo
fn priority(status: String): Number {
    match status {
        case "urgent" { return 0 }
        case "normal" { return 1 }
        case _ { return 2 }
    }
}
priority("urgent")
```

## Cicli e moduli

* `for item in collection { ... }` e `repeat count { ... }` eseguono cicli di preparazione limitati. La ricorsione è rifiutata.
* `import` risolve i moduli in modo relativo al modulo corrente e controlla la presenza di cicli. I moduli importati non riproducono mai animazioni automaticamente.

## Sintassi dei tag XML

Un tag XML chiama qualsiasi funzione—[elementi](elements.md) integrati o [funzioni](functions.md) definite dall'utente—con argomenti con nome. La funzione può restituire qualsiasi tipo.

```ebi-demo
fn badge(numeric: Number, mode: "short" | "long", label: String, active: Bool): String {
    return "{label} {numeric} {mode} {active}"
}

<badge numeric-1 mode-short label="Take" active />
```

* Un `active` da solo fornisce `true`; omettere un argomento `Bool` fornisce `false`. Usa `active={expression}` per un valore calcolato.
* Un argomento numerico può usare `numeric-1`, `numeric--1` per i valori negativi oppure un'unità come `width-24pt`.
* Una scelta di unione di stringhe letterali può usare `mode-short`. Per una `String` senza restrizioni, scrivi `label="Take"`.
* Le utility di stile mappano agli stessi nomi di parametro: ad esempio, `w-24` fornisce un argomento `width` in punti.

Il contenuto annidato tra i tag viene passato come lista `children`. Il testo semplice in una lista di elementi diventa un elemento `Text`; racchiudi un'espressione stringa tra parentesi graffe (`{"hello"}`) per passare invece un valore `String`. Le funzioni generiche inferiscono gli argomenti di tipo dagli argomenti e dai figli, oppure accettano argomenti di tipo espliciti sul tag:

```ebi-demo
fn collect<T>(children: List<T>): List<T> { return children }
fn identity<T>(value: T): T { return value }

<collect>
    <identity<Number> value-3 />
    {4}
</collect>
```

Una funzione figlio inline può restituire un elemento fisso con proprietà animate. Passa questi valori come parametri `sig` e usali sulle proprietà del figlio.
