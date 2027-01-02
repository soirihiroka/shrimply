# Modificatori

I modificatori cambiano l’aspetto o il suono di una clip. Seleziona una clip e apri **Effetto**
nell’ispettore per aggiungere un modificatore e regolarne le impostazioni.

## Come si combinano i modificatori

Ogni modificatore agisce sul risultato di quello sopra di esso. Per creare uno sfondo
per un titolo, usa **Correzione colore** per esaltare i toni caldi di un tramonto,
**Ritaglio** per inquadrare il sole e **Sfocatura gaussiana** per ammorbidire i dettagli dietro
al testo.

![Lo stesso tramonto in ogni passaggio, dallo scatto originale ai colori più caldi, a un ritaglio quadrato e a una morbida sfocatura.](../img/editor-modifier-stages.svg)

I modificatori disponibili dipendono dalla clip e dagli effetti già applicati. **Vettorizza** trasforma un'immagine in tracciati per effetti vettoriali e [transizioni](transitions.md#visual-intros-and-outros). Puoi aggiungere **Sfocatura gaussiana**, **Inverti** e altri effetti pixel direttamente a testo e forme. La sorgente rimane modificabile. Posiziona gli effetti di tracciato come **Tracciato tremolante** prima del primo effetto pixel. Spostare **Trasforma** prima o dopo una sfocatura cambia se viene scalato il disegno pulito o il risultato sfocato.

Usa **Rasterizza** quando vuoi scegliere la griglia di campionamento. Funziona anche su immagini e video. Imposta i due valori di **Dimensione** in modo indipendente. Ad esempio, su un'area di lavoro 1920 × 1080, una griglia 320 × 270 con sovracampionamento **Più vicino** assegna a ogni campione un rettangolo 6 × 4. Usa **Pixelizza** per controlli diretti sulla dimensione dei blocchi.

**Proporzioni pixel** mostra la larghezza di un campione divisa per la sua altezza in questo punto dello stack. Modificarlo cambia la scala orizzontale del successivo **Trasforma**, aggiungendo un Trasforma centrato se necessario. Modificare quella scala o la griglia di campionamento aggiorna il rapporto. Non viene salvato alcun valore di allungamento separato. Per una trasformazione inclinata, mascherata o guidata da espressioni, modifica direttamente la trasformazione.

Per riutilizzare un effetto, scegli **Copia** sulla sua scheda, quindi **Incolla modificatori** sulla clip di destinazione. **Sostituisci proprietà** (<kbd>Ctrl+Shift+V</kbd> / <kbd>⌘⇧V</kbd>) sostituisce tutte le proprietà e i modificatori sulla clip di destinazione.

**Anima un pupazzo Inochi2D da video**

1. Avvia un server di calcolo. La cattura facciale utilizza PyTorch sul dispositivo selezionato e preferisce una GPU CUDA quando disponibile. Per un server di sviluppo locale, esegui `make dev-compute-server`. La prima configurazione scarica e verifica i pesi. L'immagine del server li include per l'uso offline.
2. Nell'editor desktop, seleziona un video e aggiungi **Inochi2D** come suo primo modificatore abilitato. Scegli **Server di cattura** prima di selezionare un modello. Il valore predefinito gira su localhost. Un server remoto riceve fotogrammi JPEG ridimensionati del video, incluso lo sfondo. Usa solo un server di cui ti fidi.
3. Scegli un file `.inp` o `.inx` sotto **Modello**. Il pupazzo sostituisce l'immagine video. Disabilita il modificatore per rivedere l'originale.

Il volto più evidente in ogni fotogramma guida i parametri corrispondenti di testa, occhi, sopracciglia e bocca. Nomi convenzionali come `Head:: Yaw-Pitch`, `Eye:: Left:: Blink` e `Mouth:: Shape` funzionano automaticamente. Usa **Intensità espressione** per regolare il movimento e imposta fotogrammi chiave su **Fisica** per rilasciare o riavviare il movimento secondario.

Il pupazzo ha una propria trasformazione. La posizione è un offset dal centro dell'area di lavoro. Il ridimensionamento ridisegna la mesh alla risoluzione di output. I dettagli fini dipendono comunque dalle texture del modello.

L'anteprima può mostrare la posa a riposo o l'ultimo fotogramma risolto mentre cattura e simulazione sono in esecuzione. L'editor memorizza nella cache il movimento facciale localmente per riutilizzarlo su altri pupazzi. Reinquadrare il pupazzo lascia intatte cattura e simulazione. L'esportazione attende la posa richiesta. Se la prima cattura fallisce, controlla il server e il modello, quindi disabilita e riabilita il modificatore per riprovare.

Con la [CLI](cli.md), passa il modello quando aggiungi il modificatore. Sostituisci il progetto, l'ID della clip e il percorso del file con i tuoi. Rimuovi `--dry-run` per applicarlo.

```sh
shrimply --project shot.shrimplydb clips add-modifier --item-id "$CLIP_ID" --modifier Inochi2D --index 0 --model /path/to/avatar.inx --dry-run
```

Per il controllo diretto sui singoli parametri del rig e sui driver fisici, consulta [Inochi2D in Ebi](../ebi/elements/media.md).

## Schede clip integrate

Sopra lo stack dei modificatori, le clip visive offrono schede fisse:

- Riproduzione controlla la velocità (frazioni esatte; i valori negativi riproducono al contrario),
  la limitazione del frame rate (Nativo o una frequenza personalizzata applicata sia alla grafica sia ai
  fotogrammi chiave) e la modalità di ripetizione (Ripeti, Ping-pong, Mantieni o Vuoto).
- Stabilizzazione offre stabilizzazione camera L1 e MeshFlow (disattivata quando è attivo uno
  stream video con maschera alfa).
- Composizione controlla visibilità, sovracampionamento, opacità, metodo di fusione e una
  maschera alfa a livello di scheda.
- Trasformazione e Sfocatura di movimento impostano posizione, scala, rotazione, punto di ancoraggio,
  angolo dell’otturatore, fase e numero di campioni.

Le clip audio importate partono con un modificatore Guadagno a 0 dB a meno che un
[progetto importato](interchange.md) non specifichi un altro livello. Puoi riordinarlo, disattivarlo
o eliminarlo come qualsiasi altro modificatore.

### Attenuazione automatica dell’audio

Seleziona la clip audio e scegli **Ruolo** in **Riproduzione** o, per generatori e tastiere, in **Uscita**. Imposta la voce su **Principale** e la musica su **Sfondo**. In riproduzione e in esportazione, lo sfondo si abbassa di 12 dB quando si sente l’audio principale. Resta basso nelle pause brevi e risale gradualmente nei silenzi più lunghi.

La musica con artista e copertina oppure con artista, album e numero di traccia viene importata come sfondo. Registrazioni, file contrassegnati come parlato e file con dati insufficienti sono inizialmente audio principale. Puoi cambiare ruolo in qualsiasi momento.

## Cache di rendering

Invece di un menu proxy separato, aggiungi un modificatore Cache nel punto dello stack visivo
o audio che desideri pre-renderizzare:

- Sulle clip visive raster, aggiungi Cache, scegli un preset H.265 (Compatto, Bilanciato,
  Alto o Senza perdita) e fai clic su **Precalcola** (o **Ricalcola** dopo modifiche a monte).
- Sulle clip audio, aggiungi Cache, scegli Opus (Compatto, Bilanciato, Alto) o FLAC
  Senza perdita e fai clic su **Precalcola** / **Ricalcola**.

## Tre modi per mascherare

| Approccio | Come configurarlo | Uso tipico |
| --- | --- | --- |
| Maschera nell’intestazione della scheda | Fai clic sull’icona Maschera nell’intestazione di Composizione (su output raster) o di qualsiasi scheda modificatore raster diversa da Cache. | Limitare l’opacità o un singolo effetto (come sfocatura o color grading) a un Rettangolo, un’Ellisse o un Poligono disegnato sul canvas con controlli di sfumatura, arrotondamento e inversione. |
| Modificatore Maschera da clip a clip | Aggiungi il modificatore raster Maschera, quindi trascina il suo pulsante **Sorgente** dall’ispettore su un’altra clip visiva nella timeline. | Usare testo animato, forme, video o una scena Ebi su un’altra traccia come mascherino alfa o luma in tempo reale. |
| Segment Anything 2 | Aggiungi Segment Anything 2 (o Riempimento trasparente), posiziona punti di primo piano/sfondo o un riquadro sul canvas di anteprima e fai clic su **Analizza**. | Tracciare e isolare soggetti in movimento tra i fotogrammi video tramite un [Server di inferenza](../servers/compute-server.md). |

## Catalogo dei modificatori

| Fase o traccia | Modificatori |
| --- | --- |
| Scena 3D (`.obj`) | Terreno, Luce puntiforme, Sole, Oggetto 3D, Forma 3D, Testo 3D |
| Vettoriale | Trasforma, Opacità, Ripeti, Tracciato tremolante, Offset tracciato (solo Disegno), HSV, Maschera testo (solo Testo) |
| Raster: trasformazione e limiti | Trasforma, Ritaglia (percentuale o pixel), Pin angolari, Limiti texture, Campionamento, Distorsione lente, Vibrazione fotocamera |
| Raster: colore e tono | Correzione colore, Color grading, Curve colore, Trasformazione spazio colore, LUT, Miscelatore canali, Due tonalità, Inverti, Posterizza, Soglia, Dithering |
| Raster: sfocatura, bagliore e nitidezza | Sfocatura gaussiana, Sfocatura direzionale, Sfocatura radiale, Sfocatura zoom, Sfocatura bokeh, Tilt-shift, Nitidezza, Bagliore, Vignettatura |
| Raster: illuminazione | Riflesso lente, Scie anamorfiche, Effetto stella, Alone, Raggi di luce, Perdite di luce, Fascio di luce |
| Raster: tempo e riduzione rumore | Eco, Spostamento temporale, Riduzione rumore video |
| Raster: chiavi, mascherini e cache | Opacità, Chroma key, Luma key, Maschera, Segment Anything 2, Riempimento trasparente, Contorno alfa, Ombra esterna, Cache |
| Raster: stilizzazione e deformazione | Kuwahara, Mosaico, Punti, Mezzitoni, CRT, Rumore, Aberrazione cromatica, Rilevamento bordi, Rilievo, Erodi, Fisheye, Vortice, Rigonfiamento, Onda, Specchio, Caleidoscopio, Mappa di spostamento, Spostamento turbolento, Glitch |
| Audio | Cache, Guadagno, Pan, Intonazione, Riduzione rumore (RNNoise / DeepFilterNet), EQ a 3 bande, Filtro, Noise gate, Ampiezza stereo, Tremolo, Bitcrusher, Chorus, Compressore, Limiter, Riverbero, Primo piano, Microfono telefono, Eco, Distorsione, [Cambio voce](integrations/local-ai.md#speech-and-voice) |

Per uno zoom veloce con bordi colorati, aggiungi **Blur zoom** e aumenta **Separazione dei colori**. Sposta **Centro** sul punto che deve rimanere nitido. Per aggiungere riflessi da una sorgente luminosa, posiziona **Riflesso lente** sopra di essa. **Scie anamorfiche** ed **Bagliore a stella** rilevano le aree luminose nella clip. Aumenta **Soglia** per isolare le alte luci più intense.

In **Curve di colore**, scegli un canale e trascina i punti verticalmente. RGB e i singoli canali colore hanno cinque livelli di ingresso fissi. Le tre curve di tonalità hanno sei punti intorno alla ruota dei colori. Ogni canale conserva le proprie modifiche quando passi a un altro. Anima i singoli punti o usa **Miscela** per attenuare l'intera correzione.

Per guidare **Mappa di spostamento** con un'altra clip, trascina **Sorgente** su quella clip nella sequenza. Il rosso controlla lo spostamento orizzontale e il verde controlla lo spostamento verticale. Il grigio medio e le aree trasparenti lasciano l'immagine ferma. **Fase** ruota la direzione dello spostamento. Cancella la sorgente per tornare alla mappa procedurale.

Tre modificatori utilizzano fotogrammi precedenti della stessa clip, inclusi gli effetti sopra di essi nello stack. All'inizio di una clip usano solo i fotogrammi disponibili.

- **Eco** fonde copie precedenti della clip. Imposta **Intervallo in fotogrammi** per la distanza tra le copie e **Decadimento** per la velocità con cui la scia svanisce.
- **Spostamento temporale** scorre i fotogrammi precedenti attraverso l'immagine. **Angolo** controlla la direzione e **Fotogrammi** limita il ritardo.
- **Riduzione rumore video** allinea fino a quattro fotogrammi precedenti e attenua i pixel vicini all'interno di ciascun fotogramma. Abbassa **Soglia** per preservare più dettagli. Imposta **Intensità temporale** su zero per il solo filtraggio spaziale. Il motore di rendering desktop utilizza il flusso ottico. Il browser cerca il movimento entro un pixel.

Ogni fotogramma aggiuntivo richiede memoria. Se uno stack supera il budget del motore di rendering, abbassa **Fotogrammi** o **Copie**, oppure consolida gli effetti precedenti con **Cache**.

## Fotogrammi chiave, curve ed espressioni

Le proprietà animabili nell’ispettore dispongono dei pulsanti Fotogrammi chiave ed Espressione:

- Il grafico dei fotogrammi chiave modifica valori scalari in modalità RawValue, velocità spaziale o cromatica
  in modalità Speed e scelte discrete in modalità Step, con 73 preset di easing
  (Manim Smooth per impostazione predefinita) e copia/incolla dei fotogrammi chiave con <kbd>Ctrl+C</kbd> / <kbd>Ctrl+V</kbd>
  (<kbd>⌘C</kbd> / <kbd>⌘V</kbd>).
- Il pulsante codice accanto a una proprietà valuta un’[espressione Ebi](../ebi/expressions.md)
  a partire dal `value` corrente della proprietà (come `value + sin(t * 4) * 20`) e
  può instradare segnali tra clip nella sezione Segnali.

## Clip e strumenti Paint

Selezionando una clip Paint (creata da **Aggiungi → Aggiungi clip… → Pittura**) vengono aggiunti gli strumenti di disegno
vettoriale alla barra sinistra del pannello Anteprima:

| Strumento | Scorciatoia | Azione |
| --- | --- | --- |
| Penna | <kbd>B</kbd> | Disegna tratti vettoriali (<kbd>[</kbd> / <kbd>]</kbd> ridimensiona il pennello; i campioni scelgono una texture del pennello). |
| Riempimento | <kbd>F</kbd> | Riempie aree chiuse. |
| Gomma | <kbd>E</kbd> | Cancella segmenti di tratto. |
| Regola punti | Tieni premuto <kbd>Ctrl</kbd> | Rimodella i punti di controllo sui tratti esistenti. |
| Trasforma tratto | <kbd>T</kbd> | Sposta, ridimensiona o ruota i tratti selezionati. |
| Carta cipolla | −1 / +1 | Sovrappone fotogrammi Paint adiacenti per l’animazione fotogramma per fotogramma. |
