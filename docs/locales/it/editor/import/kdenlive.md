# Kdenlive

L'apertura di un file `.kdenlive` converte la sequenza attiva in un nuovo
progetto Shrimply. Si tratta di una conversione unidirezionale. L'importazione
utilizza i percorsi dei file multimediali originali e ignora i proxy. Consulta
[Importa](../import.md#media-handling-on-import) per la gestione di MKV e WebM.

Vengono convertite solo le righe contrassegnate come **Supportato** e
**Approssimato** riportate di seguito; tutto il resto viene omesso.

## Progetto e sequenza

| Funzionalità Kdenlive | Stato | Risultato |
| --- | --- | --- |
| Frequenza fotogrammi e dimensioni della tela | Supportato | Ricavate dal profilo del progetto. |
| Proporzioni dei pixel, modalità di scansione, metadati del colore, nome del profilo e impostazioni audio | Non importato | Shrimply mantiene i propri valori predefiniti. |
| Nome del progetto | Approssimato | Il nome del file `.kdenlive`. Il titolo del progetto di Kdenlive viene ignorato. |
| Ordine delle tracce video e audio | Supportato | Le tracce nere e le tracce di anteprima della sequenza vengono scartate. |
| Stato di attivazione della traccia | Supportato | L'impostazione di occultamento di Kdenlive (audio, video o entrambi) diventa lo stato attivo/disattivo della traccia. |
| Nomi delle tracce, blocchi, altezza, compressione, destinazione ed effetti della traccia | Non importato | Scartati. |
| Spazi vuoti, posizioni delle clip, tagli di ingresso/uscita e durate sorgente | Supportato | Posizioni, spazi vuoti e tagli seguono la frequenza fotogrammi del progetto. |
| Entrambe le corsie di una traccia Kdenlive | Approssimato | Ogni corsia non vuota diventa una traccia separata. I mix tra corsie vengono scartati. |
| Sequenze nidificate | Approssimato | Le sequenze usate nella sequenza principale diventano sequenze ripiegate. Le sequenze inutilizzate nel raccoglitore e i sottotitoli all'interno delle sequenze nidificate vengono esclusi. |
| Mix, dissolvenze incrociate, tendine e composizioni | Non importato | Scartati. |
| Marcatori della sequenza e marcatori delle clip | Approssimato | Diventano commenti con il relativo testo. La durata dell'intervallo viene mantenuta. I marcatori puntuali diventano commenti di un fotogramma. I marcatori delle clip seguono i tagli e la velocità di quella copia, inclusa la riproduzione inversa. I marcatori all'interno di una sequenza nidificata vengono mostrati sulla sequenza attiva. I commenti sovrapposti vengono posizionati su tracce separate. Una clip sia audio sia video produce un solo commento. I colori delle categorie utilizzano la tavolozza di Shrimply. I commenti non si spostano se successivamente modifichi la clip sorgente. |
| Gruppi di clip, zone, note, cartelle del raccoglitore, miniature e clip inutilizzate nel raccoglitore | Non importato | Scartati. |
| Guide di anteprima e stato dell'interfaccia dell'editor | Non importato | Scartati. |

## Media e generatori

| Sorgente Kdenlive | Stato | Risultato |
| --- | --- | --- |
| File video e audio | Supportato | Importati con il flusso video o audio selezionato. La riproduzione dipende comunque dal supporto multimediale di Shrimply. |
| JPEG, PNG, WebP, BMP, TIFF, GIF, SVG e PDF | Supportato | Importati come immagini. Per i PDF viene utilizzata la prima pagina. |
| Immagini a livelli Krita e PSD | Supportato | I livelli vengono importati. Il ridimensionamento utilizza l'interpolazione nearest-neighbor. |
| Velocità costante, riproduzione inversa e conservazione dell'intonazione | Supportato | Velocità, inversione e blocco dell'intonazione vengono mantenuti, inclusi i tagli invertiti. |
| Velocità variabile (rimappatura temporale) | Non importato | Le rampe di velocità vengono escluse. |
| Dimensioni sorgente, selezione del flusso e rotazione del media | Supportato | Importate quando sono registrate nel file. |
| Proxy | Approssimato | Viene utilizzato il file originale. Il proxy viene ignorato. |
| Colore pieno | Supportato | Importato come sfondo a tinta unita, inclusa la trasparenza. |
| Barre colore | Approssimato | Importate come Test Pattern statico di Shrimply. Gli stili delle barre di Kdenlive non corrispondono, quindi lo stile scelto viene scartato. |
| Rumore bianco | Approssimato | Importato come video e audio a rumore bianco di Shrimply. Il motivo del rumore e l'immagine stereo non vengono riprodotti e un inizio tagliato può risultare sfalsato. |
| Contatore, incluso il segnale acustico | Approssimato | Direzione, stile del testo, conteggio drop-frame, tagli e sfondo grigio diventano testo animato. I segnali acustici diventano clip sinusoidali separate da 1 kHz della durata di un fotogramma. Il carattere tipografico può differire. Gli anelli, il mirino e la lancetta dello sfondo dell'orologio vengono esclusi. |
| Altri generatori e playlist | Non importato | Lasciati come percorsi multimediali che Shrimply potrebbe non riprodurre. |
| Clip di titolo e modelli di titolo | Non importato | Esclusi. |
| Sequenze di immagini e presentazioni | Non importato | La temporizzazione delle presentazioni viene esclusa. |
| Segnaposto per media mancanti | Non importato | Rimangono mancanti. Shrimply conserva il percorso salvato. |

Le clip di barre colore, rumore bianco e contatore sono solitamente memorizzate
in file `.mlt` separati accanto al progetto. Tali file devono essere leggibili
durante l'importazione. Dopo la conversione, l'elemento di Shrimply non ha più
bisogno del file generatore.

## Effetti video

Vengono importati solo gli effetti abilitati su una clip nella sequenza. Gli
effetti sulla clip nel raccoglitore, sulla traccia o sulla sequenza vengono
saltati.

| Effetto Kdenlive | Stato | Risultato |
| --- | --- | --- |
| Trasforma | Approssimato | Posizione, scala, rotazione, punto di ancoraggio, opacità e i relativi fotogrammi chiave vengono importati, inclusa la scala non uniforme. Le trasformazioni impilate vengono combinate. Inclinazione e ritaglio a metà di una pila possono risultare imprecisi. |
| Metodi di fusione Normale e Schermo | Supportato | Gli altri metodi di fusione diventano Normale. |
| Ritaglia | Approssimato | Un ritaglio rettangolare animato viene mantenuto. Il riempimento arrotondato, circolare o colorato diventa un semplice rettangolo. Un ritaglio applicato dopo la rotazione può seguire la sorgente non ruotata. |
| Sfocatura gaussiana | Approssimato | La sfocatura del solo colore o del solo canale alfa viene mantenuta. Qualsiasi altra selezione di canali sfoca l'intera immagine. |
| Chroma key | Approssimato | Il colore chiave e la varianza (mappata sulla similarità di Shrimply, inclusa l'animazione) vengono importati. Un colore chiave animato diventa un singolo colore. Le altre impostazioni della chiave utilizzano i valori predefiniti di Shrimply. |
| Saturazione | Supportato | Importato come correzione del colore, inclusa l'animazione. |
| Spostamento tonalità | Supportato | Importato come correzione del colore, inclusa l'animazione. |
| Lift / gamma / gain | Approssimato | Il canale rosso diventa luminosità, gamma e valore. Le differenze tra i canali vengono scartate. |
| Dissolvenza dal nero o al nero | Supportato | Importata come dissolvenza in entrata o in uscita della clip. |
| Correzione selettiva del colore | Non importato | Scartata. |
| Tutti gli altri effetti video | Non importato | Scartati. |

## Maschere degli effetti

| Maschera Kdenlive | Stato | Risultato |
| --- | --- | --- |
| Forme alfa rettangolari ed ellittiche | Approssimato | Copre Ritaglia, Sfocatura gaussiana, Chroma key, Saturazione, Spostamento tonalità e Lift / gamma / gain. La maschera viene applicata a ciascun modificatore nel gruppo. |
| Altre forme di maschera, modalità, gruppi nidificati o gruppi con altri effetti | Non importato | La maschera e gli effetti raggruppati vengono esclusi. |

## Effetti audio

| Funzionalità audio Kdenlive | Stato | Risultato |
| --- | --- | --- |
| Dissolvenza in entrata e in uscita della clip | Supportato | Importata come dissolvenze audio. |
| Guadagno costante | Supportato | Importato come modificatore Guadagno in decibel. |
| Volume animato | Supportato | I fotogrammi chiave del livello diventano un modificatore Guadagno. |
| Tutti gli altri effetti audio | Non importato | Scartati. |
| Effetti audio della traccia e missaggio | Non importato | Esclusi. Vengono importati solo gli effetti sulla clip. |

## Sottotitoli

| Funzionalità sottotitoli Kdenlive | Stato | Risultato |
| --- | --- | --- |
| Sottotitoli sulla sequenza attiva (ASS) | Approssimato | Tempi, testo, interruzioni di riga e spazi unificatori vengono importati. |
| Sottotitoli nascosti | Supportato | Una traccia di sottotitoli nascosta rimane disattivata. |
| Caratteri, contorni, posizione e altri stili | Approssimato | Sostituiti con un unico sottotitolo centrato in basso. |
| Sottotitoli nelle sequenze nidificate e altri formati di sottotitoli | Non importato | Esclusi. |

## Quando l'importazione si interrompe

L'importazione non scrive nulla se la struttura del progetto non è valida o se un
effetto supportato o un file allegato necessario è danneggiato. Ciò include un
file di progetto corrotto, una frequenza fotogrammi o una sequenza mancante,
valori non validi in un effetto supportato e un PDF, un'immagine a livelli, un
file di sottotitoli o un file generatore illeggibile.

Le sorgenti MKV e WebM mancanti interrompono l'importazione. Gli altri file
multimediali mancanti possono rimanere offline durante l'importazione e
appariranno come mancanti durante la riproduzione.
