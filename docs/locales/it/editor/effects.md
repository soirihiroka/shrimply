# Modificatori

I modificatori cambiano l’aspetto o il suono di una clip. Seleziona una clip e apri **Effetto**
nell’ispettore per aggiungere un modificatore e regolarne le impostazioni.

## Come si combinano i modificatori

Ogni modificatore agisce sul risultato di quello sopra di esso. Per creare uno sfondo
per un titolo, usa **Correzione colore** per esaltare i toni caldi di un tramonto,
**Ritaglio** per inquadrare il sole e **Sfocatura gaussiana** per ammorbidire i dettagli dietro
al testo.

![Lo stesso tramonto in ogni passaggio, dallo scatto originale ai colori più caldi, a un ritaglio quadrato e a una morbida sfocatura.](../img/editor-modifier-stages.svg)

I modificatori disponibili dipendono dalla clip e dagli effetti già applicati.
**Vettorizza** trasforma un’immagine in tracciati per effetti vettoriali e
[transizioni](transitions.md#visual-intros-and-outros). **Rasterizza** trasforma
contenuti come forme o scene 3D in pixel per effetti come la sfocatura.

Per riutilizzare un effetto, scegli **Copia** sulla sua scheda, quindi **Incolla modificatori** sulla
clip di destinazione. **Sostituisci proprietà** (<kbd>Ctrl+Shift+V</kbd> / <kbd>⌘⇧V</kbd>)
sostituisce tutte le proprietà e i modificatori sulla clip di destinazione.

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

## Cache di rendering

Invece di un menu proxy separato, aggiungi un modificatore Cache nel punto dello stack visivo
o audio che desideri pre-renderizzare:

- Sulle clip visive raster, aggiungi Cache, scegli un preset H.265 (Compatto, Bilanciato,
  Alto o Senza perdita) e fai clic su **Cuoci** (o **Ricuoci** dopo modifiche a monte).
- Sulle clip audio, aggiungi Cache, scegli Opus (Compatto, Bilanciato, Alto) o FLAC
  Senza perdita e fai clic su **Cuoci** / **Ricuoci**.

## Tre modi per mascherare

| Approccio | Come configurarlo | Uso tipico |
| --- | --- | --- |
| Maschera nell’intestazione della scheda | Fai clic sull’icona Maschera nell’intestazione di Composizione (su output raster) o di qualsiasi scheda modificatore raster diversa da Cache. | Limitare l’opacità o un singolo effetto (come sfocatura o color grading) a un Rettangolo, un’Ellisse o un Poligono disegnato sul canvas con controlli di sfumatura, arrotondamento e inversione. |
| Modificatore Maschera da clip a clip | Aggiungi il modificatore raster Maschera, quindi trascina il suo pulsante **Sorgente** dall’ispettore su un’altra clip visiva nella timeline. | Usare testo animato, forme, video o una scena Ebi su un’altra traccia come mascherino alfa o luma in tempo reale. |
| Segment Anything 2 | Aggiungi Segment Anything 2 (o Riempimento trasparente), posiziona punti di primo piano/sfondo o un riquadro sul canvas di anteprima e fai clic su **Analizza**. | Tracciare e isolare soggetti in movimento tra i fotogrammi video tramite un [Server di inferenza](../servers/compute-server.md). |

## Catalogo dei modificatori

| Fase o traccia | Modificatori |
| --- | --- |
| Scena 3D (`.obj`) | Pavimento, Luce puntiforme, Sole, Oggetto 3D, Forma 3D, Testo 3D |
| Vettoriale | Trasformazione, Opacità, Ripeti, Tracciato tremolante, Scostamento tracciato (solo Paint), HSV, Maschera testo (solo Testo) |
| Raster: trasformazione e limiti | Trasformazione, Ritaglio (percentuale o pixel), Blocca angoli, Limiti texture, Campionamento, Distorsione lente |
| Raster: colore e tonalità | Correzione colore, Color grading, Mixer canali, Bicromia, Inverti, Posterizza, Soglia, Dithering |
| Raster: sfocatura, bagliore e nitidezza | Sfocatura gaussiana, Sfocatura direzionale, Sfocatura radiale, Sfocatura zoom, Nitidezza, Bagliore, Vignettatura |
| Raster: keying, mascherini e cache | Opacità, Chroma key, Luma key, Maschera, Segment Anything 2, Riempimento trasparente, Contorno alfa, Ombra esterna, Cache |
| Raster: stilizzazione e deformazione | Kuwahara, Mosaico, Mezzitoni, CRT, Rumore, Aberrazione cromatica, Rilevamento bordi, Rilievo, Erosione, Fisheye, Vortice, Rigonfiamento, Onda, Specchio, Caleidoscopio, Mappa di spostamento |
| Audio | Cache, Guadagno, Bilanciamento, Intonazione, Riduzione rumore (RNNoise / DeepFilterNet), EQ a 3 bande, Filtro, Noise gate, Ampiezza stereo, Tremolo, Bitcrusher, Chorus, Compressore, Limitatore, Riverbero, Primo piano, Microfono telefono, Eco, Distorsione, [Cambio voce](integrations/local-ai.md#speech-and-voice) |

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

Selezionando una clip Paint (creata da **Aggiungi → Aggiungi clip… → Paint**) vengono aggiunti gli strumenti di disegno
vettoriale alla barra sinistra del pannello Anteprima:

| Strumento | Scorciatoia | Azione |
| --- | --- | --- |
| Penna | <kbd>B</kbd> | Disegna tratti vettoriali (<kbd>[</kbd> / <kbd>]</kbd> ridimensiona il pennello; i campioni scelgono una texture del pennello). |
| Riempimento | <kbd>F</kbd> | Riempie aree chiuse. |
| Gomma | <kbd>E</kbd> | Cancella segmenti di tratto. |
| Regola punti | Tieni premuto <kbd>Ctrl</kbd> | Rimodella i punti di controllo sui tratti esistenti. |
| Trasforma tratto | <kbd>T</kbd> | Sposta, ridimensiona o ruota i tratti selezionati. |
| Carta cipolla | −1 / +1 | Sovrappone fotogrammi Paint adiacenti per l’animazione fotogramma per fotogramma. |
