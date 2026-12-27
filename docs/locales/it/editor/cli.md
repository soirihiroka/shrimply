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

Entrambi i comandi restituiscono un `target` che puoi passare a `--project` oppure impostare tramite `SHRIMPLY_PROJECT` (un percorso locale `.shrimp` o `SERVER_URL#PROJECT_UUID`). Imposta `SHRIMPLY_CLIP` su un UUID di clip ottenuto da `clips list` per evitare di ripetere la clip di destinazione. I flag espliciti hanno la precedenza sui valori predefiniti delle variabili d'ambiente.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

## Eseguire il rendering di un progetto

Esegui il rendering di un progetto `.shrimp` senza aprire l'editor (se esiste una sessione attiva, il rendering utilizza la sua istantanea corrente):

```console
$ shrimply render --project project.shrimp -o video.mp4
$ shrimply render --help
```

Importa prima le [sequenze esterne](interchange.md) e salvale come `.shrimp` nell'editor. Le sorgenti Blender e Manim devono essere già approvate in **Impostazioni → Sorgenti attendibili**.

## Benchmark della riproduzione

- `shrimply player performance --project project.shrimp` legge i tempi mobili medi/P95/P99 (in nanosecondi) da una sessione aperta dell'editor.
- `shrimply player benchmark --project project.shrimp --frames 120` esegue passaggi headless a freddo e a caldo sul worker di anteprima nativo e riporta throughput, latenze e profilazione per singola fase.
