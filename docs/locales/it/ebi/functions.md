# Funzioni

Assegna a una funzione parametri tipizzati e un tipo di ritorno, quindi chiamala per nome o
con la [sintassi a tag XML](syntax.md#xml-tag-syntax).

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

Le funzioni generiche supportano valori predefiniti per i parametri di tipo (`<T = Data>`) e
vincoli (`<T: Numeric>`). Passa gli argomenti di tipo nell'ordine di dichiarazione
oppure nominali, come in `choose<Right = String>(...)`. Gli argomenti posizionali
precedono quelli nominali. Un argomento di tipo omesso può comunque essere inferito o usare
il valore predefinito dichiarato. Anche gli alias di tipo generici accettano argomenti nominali.

## Funzioni pure e capacità

Le funzioni sono pure per impostazione predefinita: possono leggere i propri argomenti, i valori
`let` esterni immutabili e le funzioni ausiliarie pure, oltre a poter modificare variabili locali temporanee.
Leggere o scrivere lo stato esterno, accettare segnali live o eseguire letture
esterne richiede capacità esplicite nella dichiarazione:

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` consente parametri mutabili e scritture osservabili.
- `sig` consente parametri di tipo segnale live e valori di ritorno di tipo segnale.
- `ref` consente la lettura di stato esterno mutabile o di segnale, oppure di risorse esterne.

Le capacità fanno parte del tipo di una funzione (come `fn (value: Number): Number`
o `fn<ref> (): Number`), e il chiamante deve consentire ogni capacità richiesta dalle
funzioni chiamate. La funzione booleana `assert(condition, message=...)` e le query sui dati
in sola lettura sono pure.

## Parametri e valori di ritorno di tipo segnale

Un parametro normale campiona il valore corrente al momento della chiamata. Contrassegna un parametro
e il tipo di ritorno con `sig` (e assegna alla funzione la capacità `<sig>`) per
mantenere i valori live:

```ebi
fn<sig> twice(sig value: Number): sig Number {
    return value * 2
}

mut count = 1
sig doubled = twice(count)
let saved = doubled
count = 2
assert(doubled == 4)
assert(saved == 2)
```

Un parametro `sig` accetta anche costanti. Scrivi `: sig List<Number>` per restituire
una lista live.

## Funzioni anonime

Le funzioni anonime usano la stessa sintassi per parametri tipizzati e tipi di ritorno e catturano
i binding lessicali:

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## Applicazione parziale

Fornisci uno o più argomenti nominali a una funzione a clausola singola lasciando
aperto almeno un argomento obbligatorio per creare una nuova funzione per i parametri
rimanenti. Ebi esegue immediatamente il controllo dei tipi sugli argomenti associati. Una volta forniti tutti gli
argomenti obbligatori, Ebi chiama la funzione e riempie eventuali parametri opzionali
omessi con i relativi valori predefiniti.

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

Gli argomenti associati ordinari vengono campionati alla creazione della funzione parziale,
mentre i parametri `sig` associati rimangono live. Le funzioni parziali possono essere passate come
argomenti, restituite, memorizzate in record o liste oppure passate a
[Shader GPU](graphics/shaders.md).

## Clausole di funzione con guardia

Una funzione può dichiarare più clausole disgiunte selezionate tramite letterali stringa o
raffinementi numerici:

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int` è un raffinamento intero di `Number`. I confronti richiedono unità corrispondenti
(come `Duration <= 1s`). I domini delle clausole devono essere dimostrabilmente disgiunti: le clausole
sovrapposte causano un errore di compilazione anziché essere risolte in base all'ordine nel sorgente.

## Documentazione delle funzioni

Inserisci righe di commento consecutive con `#` o `##` direttamente sopra la dichiarazione di una funzione
per documentarla. Il language server renderizza il riepilogo Markdown al passaggio del cursore,
nel completamento e nell'aiuto alla firma. Usa `@param` per i parametri, `@returns` per il
risultato e `@example` per gli esempi:

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

Scrivi commenti di documentazione separati sopra le clausole di overload per descrivere ciascuna clausola.
