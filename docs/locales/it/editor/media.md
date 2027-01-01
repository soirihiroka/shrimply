# Media

## Aggiunta di file e formati supportati

Trascina i file nella [Sequenza](timeline.md) o nella Raccolta media, oppure
seleziona una traccia e scegli **Aggiungi → Importa media…** (o **Importa
sottotitoli…** su una traccia sottotitoli). I file video e audio vanno sulle
tracce video o audio; i file WebVTT vanno sulle tracce sottotitoli.

### Incollare link multimediali

Su desktop, incolla un link video di YouTube o X (Twitter) oppure un link diretto a un file Pixabay nella sequenza. **Incolla testo** inserisce il testo originale all'indicatore di riproduzione. **Incolla contenuto multimediale** importa un file in quella posizione e registra il link pubblico sotto **URL sorgente** nella Libreria multimediale. I progetti condivisi caricano il file importato tramite la normale sincronizzazione.

- **YouTube e X** usano l'[eseguibile yt-dlp](https://github.com/yt-dlp/yt-dlp#installation) nel tuo PATH. Per usare un'installazione specifica, inserisci il suo percorso assoluto in **Impostazioni → Integrazioni → yt-dlp**. Flatpak usa l'installazione dell'host. Installa FFmpeg per unire audio e video. Per il supporto completo a YouTube, installa [yt-dlp-ejs e un runtime supportato](https://github.com/yt-dlp/yt-dlp/wiki/EJS) come Deno o Node.js. Gli eseguibili ufficiali di yt-dlp includono yt-dlp-ejs. Shrimply ignora i file di configurazione personali di yt-dlp e importa un singolo video registrato.
- **Pixabay** supporta i file multimediali diretti su `cdn.pixabay.com` e i link di download sotto `pixabay.com/get/`. Le pagine degli elementi Pixabay non possono essere importate come file multimediali.

Shrimply avvia lo yt-dlp installato per ogni operazione di incolla di file multimediali da YouTube o X. Se un sito cambia, [aggiorna yt-dlp](https://github.com/yt-dlp/yt-dlp#update) con il gestore di pacchetti usato per installarlo, oppure esegui `yt-dlp -U` per un binario standalone ufficiale. Puoi continuare a usare la stessa versione di Shrimply.

### Remuxing di MKV e WebM

Puoi aggiungere file MKV e WebM direttamente nella sequenza. Quando [importi una sequenza](interchange.md) da un altro editor, Shrimply copia i flussi in un file MP4 o MKV compatibile. L'originale rimane al suo posto. Se una copia dovesse perdere una traccia, un canale alfa o dati di pacchetto supplementari, l'importazione si interrompe.

### Formati supportati

| Categoria | Formati |
| --- | --- |
| Contenitori video della sequenza | MP4, MOV, MKV, WebM |
| Codec video | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 e codec supportati dal decoder hardware FFmpeg del tuo backend GPU |
| RAW fotocamera (componente aggiuntivo desktop) | RED R3D (`.r3d`) e Blackmagic RAW (`.braw`) tramite [Codec non liberi](integrations/nonfree-codecs.md) |
| Immagini e documenti | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG e PDF |
| Grafica a livelli | Photoshop (`.psd`) e Krita (`.kra`, statico o animato) |
| Audio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus e WAV |
| Sottotitoli | WebVTT (`.vtt`) |
| Contenuti 3D | OBJ, GLB, PLY e 3D Gaussian Splatting |
| Scene procedurali ed esterne | [Ebi](#ebi-clips) (`.ebi` / `.sanim`), [Blender](integrations/blender.md) (`.blend`) e [Manim](integrations/manim.md) (`.py`) |

Per convertire progetti da altri editor video, consulta [Importa](interchange.md).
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

Importa file `.obj`, `.glb`, `.ply` o 3D Gaussian Splatting su una traccia video, oppure crea una scena vuota con **Aggiungi → Aggiungi clip… → Scena 3D**. Sulle scene `.obj`, aggiungi luci, piani di appoggio e primitive 3D tramite i [modificatori di Scena 3D](effects.md#modifier-catalog). Per allineare la fotocamera 3D a riprese dal vivo su un'altra traccia, consulta [Tracciamento fotocamera 3D](integrations/local-ai.md#segmentation-tracking-and-ocr).

Seleziona una clip Scena 3D e apri **Stile di render → Renderer scena** per scegliere come Shrimply disegna la scena in anteprima ed esportazione. **Ray tracing** è l'impostazione predefinita. Supporta tutti i tipi di fotocamera, illuminazione ambientale, piani di appoggio, ombre, riflessi e gli shader PBR, Toon e Profondità.

Con una fotocamera prospettica o ortografica, scegli **Rasterizzazione** per mesh con test di profondità, forme 3D e testo 3D. Questa modalità utilizza illuminazione diffusa, colori dei vertici e texture di colore base. Per una fotocamera tracciata, la proiezione deve rimanere prospettica per tutta la clip. Torna a **Ray tracing** per ripristinare le impostazioni di ray tracing salvate.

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
