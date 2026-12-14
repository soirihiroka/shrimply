# Modifica

Crea un progetto, impostane le dimensioni dell'area di disegno e la frequenza fotogrammi,
quindi aggiungi i media nella sequenza.

## Area di lavoro

L'**anteprima** mostra il montaggio. La **sequenza** dispone le clip. Seleziona una clip
per modificarne le impostazioni nell'**ispettore**.

## Tracce

| Traccia | Contenuto |
| --- | --- |
| Video | Filmati, immagini, testo ed elementi visivi generati. Le tracce superiori vengono disegnate sopra quelle inferiori. |
| Audio | Suoni, registrazioni e parlato generato. |
| Sottotitoli | Sottotitoli temporizzati che puoi renderizzare o [esportare separatamente](#captions-and-plain-text). |
| Commenti | Note della sequenza escluse dall'anteprima e dall'esportazione. |

## Modifica nella sequenza

- Trascina una clip per spostarla. Trascina un bordo per rifilarla.
- Premi <kbd>S</kbd> per dividere alla testina di riproduzione o <kbd>Q</kbd> per eseguire una rifilatura a cascata.
- Usa **Raggruppa** per spostare insieme clip correlate o **Comprimi sequenza** per
  nidificarle nella sequenza.

## Media e formati supportati

Sposta la testina di riproduzione sull'istante di inizio desiderato, seleziona la traccia
di destinazione e fai clic su <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="Aggiungi"> **Aggiungi**
nei controlli di quella traccia per scegliere
<img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/document-open-symbolic.svg" alt="Importa"> **Importa media…**
o **Importa sottotitoli…**, oppure trascina i file direttamente nella sequenza. Se sono
selezionate più tracce di quel tipo, il file viene inserito su tutte.

I file video e audio possono essere importati solo su tracce video o audio. I file WebVTT
possono essere importati solo su tracce di sottotitoli. Le importazioni MKV e WebM richiedono
conferma prima di effettuare il remuxing senza perdita in MP4 nella directory del file sorgente.
Un file MP4 esistente non viene mai sovrascritto. La sequenza utilizza il nuovo MP4 e, dopo
un'importazione riuscita, una finestra di dialogo offre la possibilità di mantenere o eliminare
l'originale (il mantenimento è l'impostazione predefinita; l'annullamento o il fallimento non
lo elimina mai).

### Formati supportati

| Tipo | Formati |
| --- | --- |
| Contenitori video per la sequenza | MP4 e MOV |
| Input video che richiedono remuxing | MKV e WebM. Shrimply copia i flussi compressi in un MP4 e inserisce quel file. L'importazione fallisce in caso di codec incompatibili, allegati o dati supplementari dei pacchetti come la trasparenza VP9 WebM. |
| Codec video | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 e altri codec supportati dal decodificatore hardware FFmpeg del backend GPU attivo |
| Camera RAW (componente aggiuntivo opzionale) | Blackmagic RAW (`.braw`) e RED (`.r3d`) tramite [Codec non liberi](integrations/nonfree-codecs.md) |
| Immagini e documenti | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG e PDF |
| Audio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus e WAV |
| Sottotitoli | WebVTT |
| Immagini a livelli | PSD e Krita |
| Contenuti 3D | OBJ, GLB e PLY |
| Scene esterne e procedurali | [Blender](integrations/blender.md), [Manim](integrations/manim.md) ed [Ebi](#ebi-clips) |

La riproduzione e la decodifica video richiedono una GPU supportata. Consulta i
[requisiti di piattaforma](install.md). Per convertire sequenze esistenti da altri
editor, consulta [Importa](import.md).

### Clip Ebi

Trascina un file `.ebi` su una traccia video (è accettata anche la vecchia estensione `.sanim`).
Il salvataggio dello script, di un modulo importato o di un file di dati aggiorna la clip.
Estendi la clip se l'animazione diventa più lunga. I valori esposti con
[`reflect(...)`](../ebi/variables.md#reflected-inputs) compaiono nell'ispettore.

Nella CLI, usa `shrimply ebi get --help` e
`shrimply ebi set --help` per ispezionare o modificare i parametri riflessi.

### Crea e registra media

- **Crea media:** usa **Aggiungi** in un punto vuoto di una traccia. I nuovi elementi si fermano
  prima della clip successiva. La sintesi vocale e la generazione video richiedono un
  [server di calcolo](../compute-server/install.md).
- **Registrazione schermo:** su una traccia video, apre il selettore di acquisizione del sistema
  e si ferma prima della clip successiva su quella traccia.
- **Microfono:** su una traccia audio, registra dall'ingresso predefinito.

La riproduzione avanza durante la registrazione e la clip registrata inizia dalla posizione
originale della testina di riproduzione.

## Modificatori, fotogrammi chiave e transizioni

I modificatori vengono eseguiti dall'alto verso il basso. Seleziona una clip per vedere i
modificatori disponibili nell'ispettore. Usa **Incolla modificatori** per riutilizzare uno
stack copiato su un'altra clip.

- **Fotogrammi chiave e animazione:** aggiungi un fotogramma chiave alla testina di riproduzione,
  quindi usa il grafico dei fotogrammi chiave per regolare tempistiche e interpolazione. Usa le
  [espressioni delle proprietà](../ebi/expressions.md) per l'animazione procedurale.
- **Riproduzione:** usa **Opzioni → Riproduzione → Frequenza fotogrammi** per limitare la
  frequenza di aggiornamento di una clip visiva e delle relative proprietà animate con fotogrammi
  chiave. Scegli **Nativa** per la cadenza abituale della sorgente. Il limite si applica in
  anteprima ed esportazione e il grafico dei fotogrammi chiave mantiene la propria temporizzazione
  nella sequenza. Il pannello Riproduzione offre anche velocità e ripetizione dove supportate.
- **Modificatori video:** i modificatori vettoriali operano sui tracciati e i modificatori raster
  operano sui pixel. Un modificatore che converte tra i due tipi modifica quali modificatori
  possono seguirlo.
- **Transizioni:** trascina verso l'interno dall'angolo **in alto a sinistra** o **in alto a destra**
  di una clip video o audio per aggiungere una dissolvenza in entrata o in uscita e trascina la
  maniglia interna per ridimensionarla. Per aggiungere una transizione tra due clip, fai clic
  sulla **parte superiore del taglio** dove due clip si toccano sulla stessa traccia (rimuovi
  prima le dissolvenze sui singoli bordi), trascina una delle maniglie esterne per ridimensionarla
  oppure fai clic su di essa per modificarne le impostazioni nell'ispettore.

## Esporta

<span id="export-types"></span>

### Video e animazione

| Codec video | Tipi di file | Codificatori hardware | Trasparenza |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux e Windows), VA-API (AMD e Intel su Linux), VideoToolbox (macOS), MediaCodec (Android) | No |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux e Windows) | No |
| VP8 | MKV, WebM, AVI | Solo CPU | MKV e WebM |
| VP9 | MP4, MKV, WebM, AVI | Solo CPU | MKV e WebM |
| ProRes | MOV, MKV, AVI | Solo CPU | Profili 4444 e 4444 XQ |
| PNG | MOV, MKV, AVI | Solo CPU | Sì |
| QuickTime Animation | MOV | Solo CPU | Sì |
| FFV1 | MP4, MOV, MKV, AVI | Solo CPU | Sì |
| Animated PNG | APNG | Solo CPU | Sì |
| GIF | GIF | Solo CPU | Alfa dello sfondo inferiore a 128 |

La disponibilità dei codificatori dipende dalla build e dal dispositivo. H.264, H.265 e AV1
dispongono anche di codificatori software. Android può usare i codificatori software MediaCodec
per H.264 e H.265 quando il dispositivo li fornisce.

### Audio

| Codec audio | File audio autonomi | Contenitori video |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | Nessuno | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | Nessuno | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16 bit) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

### Sottotitoli e testo semplice

| Formato o opzione | Output |
| --- | --- |
| **YTT** | Stile YouTube, posizionamento, testo ruby e intervalli temporizzati. |
| **ASS** | Stile, posizionamento, rotazione e apparizioni temporizzate. Il testo verticale diventa orizzontale. |
| **WebVTT** | Enfasi, testo ruby, temporizzazione interna al cue, CSS supportato e posizionamento. Il testo ruotato diventa orizzontale. |
| **SRT** | Testo ed enfasi. Il testo ruby diventa `base (annotation)`. |
| **TXT** | Testo dei sottotitoli con interruzioni di riga e righe vuote tra un sottotitolo e l'altro. |
| **Tracce** | Unisci le tracce abilitate oppure esporta un file per traccia come `name-track-N.extension`. I sottotitoli vuoti vengono saltati. |

<span id="command-line-rendering"></span>
Per il rendering headless da terminale, consulta [CLI](cli.md#render-a-project).
