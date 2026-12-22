# Media

## Aggiunta di file e formati supportati

Trascina i file nella [Sequenza](timeline.md) o nella Raccolta media, oppure
seleziona una traccia e scegli **Aggiungi → Importa media…** (o **Importa
sottotitoli…** su una traccia sottotitoli). I file video e audio vanno sulle
tracce video o audio; i file WebVTT vanno sulle tracce sottotitoli.

### Incollare link multimediali

Sul desktop, incolla un link nella timeline e scegli **Incolla testo** o **Incolla contenuto multimediale**. Il file importato conserva l’URL di origine. YouTube e X usano la versione locale di [yt-dlp](https://github.com/yt-dlp/yt-dlp#update). Aggiornala con il gestore di pacchetti. Per le pagine di Pixabay scegli il download nel browser.

### Remuxing di MKV e WebM

L'apertura di un file `.mkv` o `.webm` richiede conferma prima di copiarne i
flussi senza perdita di qualità in un nuovo `.mp4` nella stessa cartella (i file
`.mp4` esistenti non vengono mai sovrascritti). Dopo l'inserimento, una finestra
di dialogo propone di mantenere o eliminare il file originale; mantenere è
l'opzione predefinita e annullare o un errore non lo elimina mai. I file con
codec incompatibili, allegati o pacchetti alfa VP9 non possono essere sottoposti
a remuxing.

### Formati supportati

| Categoria | Formati |
| --- | --- |
| Contenitori video della sequenza | MP4 e MOV |
| Input video con remuxing | MKV e WebM (copiati senza perdita in MP4 all'importazione) |
| Codec video | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 e codec supportati dal decoder hardware FFmpeg del tuo backend GPU |
| RAW fotocamera (componente aggiuntivo desktop) | RED R3D (`.r3d`) e Blackmagic RAW (`.braw`) tramite [Codec non liberi](integrations/nonfree-codecs.md) |
| Immagini e documenti | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG e PDF |
| Grafica a livelli | Photoshop (`.psd`) e Krita (`.kra`, statico o animato) |
| Audio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus e WAV |
| Sottotitoli | WebVTT (`.vtt`) |
| Contenuti 3D | OBJ, GLB, PLY e 3D Gaussian Splatting |
| Scene procedurali ed esterne | [Ebi](#ebi-clips) (`.ebi` / `.sanim`), [Blender](integrations/blender.md) (`.blend`) e [Manim](integrations/manim.md) (`.py`) |

Per convertire progetti da altri editor video, consulta [Importa](import.md).
Per clip generate di parlato, video e audio, consulta
[IA locale](integrations/local-ai.md) e [Google AI](integrations/google-ai.md).

## Krita e immagini a livelli

Le clip PSD e `.kra` espongono singoli selettori di visibilità dei livelli
nell'Ispettore. I file `.kra` animati utilizzano la frequenza fotogrammi e
l'intervallo di riproduzione salvati in Krita, incluso l'ultimo fotogramma:

- Apri **Krita → Modalità** nell'Ispettore per passare tra **Video** (riproduce
  disegni per fotogramma, fotogrammi chiave di opacità e maschere di
  Trasformazione libera animate) e **Fotogramma singolo** (congela il fotogramma
  e la maschera di trasformazione attivi al salvataggio del file, mantenendo la
  durata della clip e i selettori dei livelli).
- I collegamenti audio di Krita vengono ignorati (importa i file audio
  separatamente su una traccia audio). Le maschere warp, cage, liquify e mesh
  non sono supportate.

## Clip Ebi

Trascina un file `.ebi` su una traccia video oppure crea uno script incorporato
da **Raccolta media → + → Nuovo file Ebi** (funzionano anche i vecchi file
`.sanim`). Il salvataggio dello script, di un modulo importato o di un file di
dati ricarica automaticamente la clip:

- I valori dichiarati con [`reflect(...)`](../ebi/variables.md#reflected-inputs)
  appaiono come controlli nell'Ispettore in Effetto, mentre i valori `export` /
  `sig` collegano le clip sotto Signals (o tramite `shrimply ebi get` e
  `shrimply ebi set`).
- Passa a **Sorgente** nell'Ispettore per modificare lo script (e attiva
  **Anteprima** per riprodurre la scena isolata), oppure apri
  [Scopes](index.md#scopes-and-audio-monitor) per ispezionare l'Albero degli
  elementi Ebi dal vivo e selezionare elementi sull'area di disegno.
- I cue con nome [`wait_until("cue", at=...)`](../ebi/animation.md#sync-with-narration)
  appaiono lungo il bordo inferiore della clip. Trascina un marcatore cue
  orizzontalmente nella sequenza (o modificane il timestamp nell'Ispettore) per
  risincronizzare le pause con la narrazione senza spostare i cue successivi.

## Contenuti 3D

Importa file `.obj`, `.glb`, `.ply` o 3D Gaussian Splatting su una traccia video,
oppure crea una scena vuota con **Aggiungi → Aggiungi clip… → Scena 3D**. Nelle
scene `.obj`, aggiungi luci, piani di appoggio e primitive 3D tramite i
[modificatori Scena 3D](effects.md#modifier-catalog). Per allineare la
fotocamera 3D a riprese reali su un'altra traccia, consulta il
[tracciamento fotocamera 3D](integrations/local-ai.md#segmentation-tracking-and-ocr).

## Sottotitoli

Aggiungi una traccia sottotitoli e trascinavi un file `.vtt` (**Aggiungi →
Importa sottotitoli…**), crea cue manualmente o trascrivi una traccia audio con
il [riconoscimento vocale IA locale](integrations/local-ai.md#speech-and-voice):

- Seleziona una clip sottotitoli per modificarne testo e direzione di scrittura
  (Orizzontale, Verticale RTL, Verticale LTR, Ruotato LTR, Ruotato RTL) in
  **Testo**.
- Attiva le sovrascritture di Layout e Aspetto per singola clip (font, scala,
  colori di testo/sfondo e stile dei bordi) in **Effetto**.
- Imposta la dimensione del font e lo sfondo dei sottotitoli per l'intero
  progetto in **Impostazioni → Aspetto**, i tag lingua della traccia in
  **Traccia** e le opzioni di output dei sottotitoli in
  [Esporta](export.md#captions-and-plain-text).
