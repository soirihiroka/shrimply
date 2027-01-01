# Timeline

## Tracce

| Traccia | Contenuto |
| --- | --- |
| Video | Filmati, immagini, testo, forme, disegni Paint, scene 3D e clip procedurali. Le tracce superiori vengono disegnate sopra quelle inferiori. |
| Audio | Musica, dialoghi, registrazioni e parlato generato. |
| Sottotitoli | Sottotitoli temporizzati che puoi renderizzare nel video o [esportare separatamente](export.md#captions-and-plain-text). |
| Commenti | Note della timeline con codice colore escluse dall’anteprima e dall’esportazione. |

Fai clic su <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="Aggiungi"> **Aggiungi**
nell’intestazione di una traccia (oppure trascina i file dal file manager o dal Contenitore media) per inserire
i media alla testina di riproduzione. Quando sono selezionate più tracce dello stesso tipo, il
file viene aggiunto a ciascuna di esse. Gli elementi appena creati si fermano prima della clip successiva su
quella traccia.

Per trasformare i sottotitoli in testo modificabile, seleziona uno o più sottotitoli, fai clic con il tasto destro su uno di essi e scegli **Converti in clip di testo**. Ogni sottotitolo selezionato si sposta su una nuova traccia video per la sua traccia sorgente e mantiene i suoi tempi di inizio e fine. I sottotitoli non selezionati rimangono al loro posto.

Per sostituire un'intera traccia dei sottotitoli, fai clic con il tasto destro sulla sua intestazione e scegli **Converti in traccia video**. Il testo convertito appare nel video e non viene più incluso nelle esportazioni dei sottotitoli. Annulla ripristina i sottotitoli originali.

## Barra degli strumenti e modalità di collisione al trascinamento

La barra verticale sul bordo sinistro della timeline controlla l’aggancio magnetico,
gli strumenti del puntatore e cosa succede quando una clip trascinata si sovrappone a clip esistenti:

| Gruppo | Strumento | Scorciatoia | Comportamento |
| --- | --- | --- | --- |
| Aggancio | Calamita | <kbd>N</kbd> | Aggancia spostamenti, rifilature e tagli alla testina di riproduzione, ai bordi delle clip, ai cicli di ripetizione e ai [battiti rilevati](#beat-detection). |
| Cursore | Puntatore | <kbd>V</kbd> | Seleziona, trascina e rifila le clip (<kbd>Alt+X</kbd> alterna tra Puntatore e Taglia). |
| Cursore | Taglia | <kbd>C</kbd> | Fai clic su una clip per dividerla a quel fotogramma. |
| Modalità trascinamento | Sovrascrivi / Inserisci | <kbd>Alt+O</kbd> | Rifila o divide le clip sottostanti nel punto in cui rilasci una clip. |
| Modalità trascinamento | Blocca | <kbd>Alt+B</kbd> | Ferma le clip trascinate contro le clip adiacenti sulla stessa traccia. |
| Modalità trascinamento | Nuova traccia | <kbd>Alt+N</kbd> | Posiziona le clip in collisione su una nuova traccia invece di sovrascrivere. |

## Modifica, gruppi e sequenze compresse

- Trascina il bordo sinistro o destro di una clip per rifilarla, premi <kbd>S</kbd> per dividere tutte
  le tracce alla testina di riproduzione (<kbd>Ctrl+K</kbd> / <kbd>⌘K</kbd> divide solo le clip
  selezionate), oppure premi <kbd>Q</kbd> e <kbd>W</kbd> per rifilare a cascata l’inizio o la fine della clip
  fino alla testina di riproduzione.
- Seleziona le clip (o fai clic su uno spazio vuoto su una traccia) e premi <kbd>D</kbd> o
  <kbd>Delete</kbd> per eliminare; usa <kbd>Shift+D</kbd> o <kbd>Shift+Delete</kbd>
  per eliminare a cascata e chiudere il vuoto. Su desktop, fai clic destro su una clip audio e
  scegli **Rimuovi silenzi** per tagliare automaticamente gli intervalli silenziosi.
- Premi <kbd>Ctrl+G</kbd> / <kbd>⌘G</kbd> per raggruppare le clip in modo che si spostino insieme
  (<kbd>Ctrl+Shift+G</kbd> / <kbd>⌘⇧G</kbd> separa il gruppo).
- Fai clic destro sulle clip selezionate e scegli **Comprimi sequenza** per nidificarle direttamente sulla
  timeline. All’interno di una sequenza compressa espansa, fai clic destro per aggiungere tracce in alto
  o in basso, spostare di nuovo le clip all’esterno o scegliere **Scollega cartella** per separare
  una copia indipendente.

## Rilevamento del battito

Shrimply può analizzare clip ritmiche e musicali per tracciare linee di battuta e di battito lungo
la timeline, consentendo un montaggio sincronizzato con il ritmo.

![Griglia di rilevamento del battito con linee verdi continue di battuta dotate di punti ogni quattro battiti e linee verdi tratteggiate per i battiti](../img/editor-beat-grid.svg)


### Attivare l’aggancio ai battiti

L’aggancio ai battiti combina l’analisi per singola clip con l’aggancio della timeline:

1. Seleziona una clip audio basata su file e attiva **Rilevamento beat** nella
   scheda Effetto dell’ispettore (oppure fai clic destro sulla clip audio nella timeline e
   scegli **Attiva rilevamento dei beat**).
2. Attiva la Calamita (<kbd>N</kbd>) sulla barra degli strumenti.
3. Fai clic destro sull’intestazione a sinistra del righello temporale per aprire il menu Timeline.
   Verifica che **Mostra battute** sia attivo (impostazione predefinita).

### Leggere ed eliminare i marcatori di battito

- Ogni 4° battito (una battuta) disegna una linea verde continua attraverso le tracce con un punto verde
  sulla clip audio; i battiti intermedi disegnano linee verdi tratteggiate. Rimpicciolendo la vista,
  vengono nascoste prima le linee di battito e poi le linee di battuta ai livelli di zoom più ampi.
- I marcatori seguono automaticamente la [velocità di riproduzione](effects.md#built-in-clip-cards) della clip
  (inclusa la riproduzione inversa) e la modalità di ripetizione, agganciandosi alla griglia dei fotogrammi
  del progetto.
- Le clip senza un ritmo regolare segnalano *Nessun battito affidabile rilevato*. I marcatori di battito
  sono automatici e non possono essere trascinati manualmente; disattiva **Rilevamento beat** sulla
  clip per rimuoverli.

## Registrazione e acquisizione dal vivo

- Sposta l'indicatore di riproduzione al tempo di inizio e fai clic sull'icona Registra nell'intestazione di una traccia video o audio. La riproduzione scorre durante la cattura e si arresta automaticamente prima della clip successiva su quella traccia.
- Fai clic con il tasto destro sull'icona Registra di una traccia per scegliere tra ingressi microfono, **Registrazione schermo** (desktop) o ingressi fotocamera (web).
- Scegli **Aggiungi → Aggiungi clip… → Video dal vivo** o **Microfono dal vivo** per posizionare uno slot di cattura riutilizzabile nella sequenza e controllare la registrazione dall'Ispettore.
- Su Android, seleziona una clip **Video dal vivo** e scegli una fotocamera in **Ingresso dal vivo**. Tocca **Abilita fotocamera** per un progetto locale o **Condividi fotocamera con il progetto** per un progetto condiviso. Consenti l'accesso alla fotocamera e tocca **Registra clip**. La cattura è solo video. Uscire dall'editor arresta la fotocamera.

## Scorciatoie da tastiera e preset

Premi <kbd>Ctrl+?</kbd> / <kbd>⌘?</kbd> (o scegli **Scorciatoie** dal
menu del progetto) per cercare e personalizzare le associazioni in tutti e nove gli ambiti, oppure
importare ed esportare file `shrimply-shortcuts.toml`. Il selettore di preset include
Shrimply (predefinito), Premiere Pro, DaVinci Resolve, Final Cut Pro, Kdenlive,
VEGAS Pro, CapCut, Windows e Bog.

| Scorciatoia predefinita | Azione |
| --- | --- |
| <kbd>Space</kbd>, <kbd>K</kbd>, <kbd>L</kbd> | Riproduci/Pausa, Pausa e Riproduci avanti (premi di nuovo <kbd>L</kbd> per aumentare la velocità) |
| <kbd>Left</kbd> / <kbd>Right</kbd> (<kbd>Shift</kbd> per ±5) | Avanza o arretra di 1 fotogramma (o 5 fotogrammi) |
| <kbd>Up</kbd> / <kbd>Down</kbd> | Salta al punto di modifica precedente o successivo |
| <kbd>S</kbd> / <kbd>Ctrl+K</kbd> (<kbd>⌘K</kbd>) | Dividi tutte le tracce / dividi le clip selezionate alla testina di riproduzione |
| <kbd>Q</kbd> / <kbd>W</kbd> | Rifila a cascata l’inizio o la fine della clip fino alla testina di riproduzione |
| <kbd>D</kbd> / <kbd>Shift+D</kbd> | Elimina selezione o spazio vuoto / elimina a cascata la selezione |
| <kbd>Ctrl+D</kbd> (<kbd>⌘D</kbd>) / <kbd>Ctrl+R</kbd> (<kbd>⌘R</kbd>) | Duplica selezione / modifica velocità della clip |
| <kbd>Ctrl+Shift+V</kbd> (<kbd>⌘⇧V</kbd>) | Sostituisci proprietà sulle clip selezionate |
| <kbd>Z</kbd> / <kbd>F11</kbd> (<kbd>⌘⌃F</kbd>) | Attiva/disattiva zoom della timeline / anteprima a schermo intero |
