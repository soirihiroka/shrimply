# CLI

Su desktop, scegli **Installa** in **Impostazioni → Integrazioni → Riga di comando** per aggiungere `shrimply` ed `ebi` al tuo `PATH` (riapri poi il terminale). Il collegamento `ebi` esegue la [CLI di Ebi](../ebi/cli.md) tramite lo stesso eseguibile.

## Trovare un comando

```console
$ shrimply --help
$ shrimply cli search "trim a clip"
$ shrimply clips trim --help
$ shrimply schema clips trim
```

Usa `--project PATH` per selezionare un progetto e `--dry-run` per visualizzare in anteprima le modifiche supportate.

## Progetti e sessioni attive

```console
$ shrimply project list --server http://localhost:27486 --query "Demo"
$ shrimply project sessions list
```

Entrambi i comandi restituiscono un `target` che puoi passare a `--project` o impostare tramite `SHRIMPLY_PROJECT` (un percorso `.shrimplydb` locale o `SERVER_URL#PROJECT_UUID`). Imposta `SHRIMPLY_CLIP` sull'UUID di una clip da `clips list` per evitare di ripetere il target della clip. I flag espliciti sovrascrivono i valori predefiniti dell'ambiente.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

Per un nuovo progetto desktop, scegli un percorso database non utilizzato. Apri un'istantanea `.shrimp` esistente per importarne una nuova copia. Ometti `--destination` per usare un nome file inutilizzato accanto all'istantanea.

```console
$ shrimply --project demo.shrimplydb project create --name Demo
$ shrimply --project demo.shrimplydb project export --destination demo.shrimp
$ shrimply --project demo.shrimp project open --destination review.shrimplydb
$ shrimply --project review.shrimplydb project history list --grouped
$ shrimply --project review.shrimplydb project history checkout --revision 0
```

Usa il `target` restituito come successivo argomento `--project` per modificare quel checkout. Un semplice percorso di database segue il ramo predefinito. I progetti locali e condivisi utilizzano gli stessi [comandi della cronologia](../servers/project-server.md#cli-version-history).

## Eseguire il rendering di un progetto

Esegui il rendering di un progetto `.shrimplydb` senza aprire l'editor (se esiste una sessione attiva, il rendering usa la sua istantanea corrente):

```console
$ shrimply render --project project.shrimplydb -o video.mp4
$ shrimply render --help
```

Importa prima le [sequenze esterne](interchange.md) e salvale come `.shrimplydb` nell'editor. Le sorgenti Blender e Manim devono essere già approvate in **Impostazioni → Sorgenti attendibili**.

## Benchmark della riproduzione

- `shrimply player performance --project project.shrimplydb` legge i tempi medi mobili/P95/P99 (in nanosecondi) da una sessione dell'editor aperta.
- `shrimply player benchmark --project project.shrimplydb --frames 120` misura solo il worker di anteprima. Riporta throughput, latenze e profilazione per fase. Aggiungi `--replays 1` per una prima riproduzione e una ripetizione al frame rate del progetto prima dei passaggi di throughput. Usa `--preview-extent '[1280,720]'` per impostare i limiti dell'anteprima del worker.
- `shrimply player benchmark --project project.shrimplydb --editor --frames 120 --replays 1` apre una finestra separata dell'editor, riproduce due volte i primi 120 fotogrammi, quindi chiude la finestra e riporta il risultato. L'editor usa la sua dimensione di anteprima effettiva.

Entrambe le modalità di benchmark leggono il progetto salvato. Usa `--dry-run` per convalidare la richiesta senza avviare la riproduzione e `--if-revision REVISION` per richiedere una specifica revisione del contenuto.

Mantieni visibile la finestra del benchmark e lascia invariati il trasporto e le dimensioni della finestra. La modalità editor richiede un database locale o un progetto condiviso. L'editor riproduce con le sue consuete impostazioni di audio, sequenza e anteprima. Un'esecuzione riporta i limiti di anteprima richiesti in pixel e le dimensioni della texture di ogni immagine presentata. Il rendering dell'anteprima senza limiti ha un'estensione nulla.

Ogni voce in `presentations` corrisponde a un fotogramma di progetto pianificato. Registra i tempi di richiesta, completamento del worker e presentazione della finestra relativi all'inizio della riproduzione. Presentazione significa che l'editor ha inviato il buffer della finestra al compositore. Questo non misura la scansione fisica del display.

- `latency_ns` misura dal confine del fotogramma pianificato sul clock di riproduzione alla presentazione, con la durata effettiva della richiesta come limite inferiore.
- `missed_frames` include i fotogrammi in ritardo, saltati e non presentati. `max_consecutive_misses` indica la sequenza più lunga.
- `p95_ns` classifica l'intero passaggio. Una presentazione mancante viene classificata dopo ogni latenza misurata. Se ciò colloca il 95° percentile tra i fotogrammi mancanti, il risultato è nullo.
- `p95_delivery_interval_ns` misura gli intervalli tra immagini presentate successive. Le righe di temporizzazione in `profile` coprono solo i campioni più recenti.
