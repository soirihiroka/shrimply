# Kdenlive

Shrimply importa ed esporta file di progetto Kdenlive (`.kdenlive`, MLT XML).
L'importazione utilizza i percorsi dei file multimediali originali e ignora i
proxy; l'esportazione scrive un progetto `.kdenlive` autonomo che fa
riferimento ai tuoi file multimediali locali. Consulta
[Interscambio di timeline](../interchange.md#media-handling) per la gestione
dei percorsi dei media e di MKV/WebM.

Vengono trasferite solo le righe **Supportato** e **Approssimato**; tutto il
resto viene omesso.

## Progetto e sequenza

| Funzionalità Kdenlive | Importazione | Esportazione | Note |
| --- | --- | --- | --- |
| Frequenza fotogrammi e dimensioni della tela | Supportato | Supportato | Lette da e scritte nel `<profile>` di MLT. |
| Proporzioni dei pixel, modalità di scansione, metadati del colore, nome del profilo e impostazioni audio | Non importato | Non esportato | Shrimply mantiene i propri valori predefiniti in importazione e scrive metadati 709 progressivi a pixel quadrati in esportazione. |
| Nome del progetto | Approssimato | Supportato | L'importazione usa il nome del file `.kdenlive`; l'esportazione scrive il nome del progetto Shrimply sul tractor della sequenza principale. |
| Ordine delle tracce video e audio | Supportato | Supportato | Le tracce nere e di anteprima della sequenza vengono ignorate in importazione; l'esportazione crea un `black_track` standard più i tractor delle tracce audio e video. |
| Stato di attivazione della traccia | Supportato | Supportato | Mappato da e verso l'attributo MLT `hide` (`audio`, `video` o `both`). |
| Guadagno audio della traccia | Approssimato | Supportato | I filtri costanti `volume` / `gain` della traccia vengono mappati direttamente da e verso il guadagno della traccia audio di Shrimply. |
| Spazi vuoti, posizioni delle clip, tagli di ingresso/uscita e durate sorgente | Supportato | Supportato | Posizioni, spazi `<blank>` e tagli inclusivi MLT `in`/`out` seguono la frequenza fotogrammi del progetto. |
| Entrambe le corsie di una traccia Kdenlive | Approssimato | Non esportato | In importazione, ogni corsia non vuota diventa una traccia separata e i mix tra corsie vengono scartati. |
| Sequenze nidificate | Approssimato | Approssimato | Le sequenze nidificate utilizzate diventano sequenze ripiegate in importazione e sequenze `<tractor>` nidificate in `main_bin` in esportazione. |
| Mix, dissolvenze incrociate, tendine e composizioni | Non importato | Non esportato | Mix e composizioni a livello di traccia vengono omessi; le dissolvenze ai bordi delle clip sono supportate (vedi Effetti video/audio sotto). |
| Guide della sequenza e marcatori delle clip | Approssimato | Approssimato | Guide della sequenza e colori delle categorie vengono mappati da e verso i commenti della timeline; i marcatori delle clip si collegano tramite `kdenlive:markers`. Le guide puntuali durano un fotogramma in importazione. |
| Gruppi di clip, zone, note, cartelle del raccoglitore, miniature e clip inutilizzate nel raccoglitore | Non importato | Non esportato | Scartati. |

## Media e generatori

| Sorgente Kdenlive | Importazione | Esportazione | Note |
| --- | --- | --- | --- |
| File video e audio | Supportato | Supportato | Preserva lo stream video/audio selezionato (`vstream`/`astream`) e lo stato disabilitato della clip. |
| JPEG, PNG, WebP, BMP, TIFF, GIF, SVG e PDF | Supportato | Supportato | Importati come immagini (prima pagina per PDF); esportati come producer `avformat` locali. |
| Immagini a livelli Krita e PSD | Supportato | Supportato | I livelli vengono importati con ridimensionamento nearest-neighbor. |
| Velocità costante, riproduzione inversa e conservazione dell'intonazione | Supportato | Supportato | Trasferito tramite MLT `timewarp` (`warp_speed`, `warp_resource`, `warp_pitch`). I fermi immagine vengono esportati con il filtro MLT `freeze`. |
| Velocità variabile (rimappatura temporale) | Non importato | Non esportato | Le rampe di velocità vengono omesse; usa `.fcpxml` per le rampe di velocità. |
| Dimensioni sorgente, selezione del flusso e rotazione del media | Supportato | Supportato | La selezione del flusso si trasferisce in entrambe le direzioni; la rotazione EXIF/del contenitore viene letta in importazione. |
| Proxy | Approssimato | Non esportato | L'importazione usa sempre il percorso del file originale e ignora i proxy. |
| Colore pieno | Supportato | Supportato | Trasferito tramite producer MLT `color`, canale alfa incluso. |
| Barre colore | Approssimato | Approssimato | Mappato tra `frei0r.test_pat_B` e Test Pattern di Shrimply. |
| Rumore bianco | Approssimato | Approssimato | Mappato tra MLT `noise` e il generatore Rumore bianco di Shrimply. |
| Contatore, incluso il segnale acustico | Approssimato | Non esportato | Importato come testo animato più clip sinusoidali da 1 kHz della durata di un fotogramma. |
| Clip di titolo (`kdenlivetitle`) | Non importato | Approssimato | L'esportazione scrive le clip di testo di Shrimply come XML `kdenlivetitle` (`QGraphicsTextItem`) con carattere, dimensione, colore, grassetto/corsivo e allineamento. |
| Sequenze di immagini, presentazioni e segnaposto per media mancanti | Non importato | Non esportato | I percorsi dei media mancanti vengono conservati per il ricollegamento in importazione. |

Le clip di barre colore, rumore bianco e contatore nei progetti Kdenlive sono
solitamente memorizzate in file `.mlt` separati accanto al progetto; tali file
devono essere leggibili durante l'importazione.

## Effetti video

In importazione vengono importati solo gli effetti abilitati su una clip nella
sequenza (gli effetti sulla clip nel raccoglitore, sulla traccia o sulla
sequenza vengono saltati).

| Effetto Kdenlive | Importazione | Esportazione | Note |
| --- | --- | --- | --- |
| Trasforma (`qtblend`) | Approssimato | Approssimato | Posizione, scala, rotazione, opacità e fotogrammi chiave vengono trasferiti in entrambe le direzioni (inclusa la scala non uniforme). Le trasformazioni impilate vengono combinate in importazione. |
| Metodi di fusione (`qtblend`) | Supportato | Supportato | Normale, Aggiungi, Moltiplica, Schermo, Sovrapponi, Scurisci, Schiarisci, Scherma colore, Brucia colore, Luce intensa, Luce soffusa, Differenza ed Esclusione vengono mappati nativamente. I metodi non riconosciuti diventano Normale. |
| Ritaglia (`qtcrop`) | Approssimato | Approssimato | Il ritaglio rettangolare animato viene trasferito in entrambe le direzioni. Il riempimento arrotondato, circolare o colorato diventa un semplice rettangolo in importazione. |
| Sfocatura gaussiana, a riquadro e direzionale | Approssimato | Approssimato | `avfilter.gblur` preserva i piani RGB/Alfa/RGBA e i fotogrammi chiave; `avfilter.dblur` preserva raggio e angolo; la sfocatura a riquadro approssima con sfocatura gaussiana in importazione. |
| Chroma key e luma key | Approssimato | Approssimato | `chroma` (colore chiave, similarità) e `frei0r.lumakey` (soglia, morbidezza, inverti) si trasferiscono con fotogrammi chiave. |
| Lift / gamma / gain e bilanciamento del bianco | Supportato | Supportato | `lift_gamma_gain` RGB per canale e la temperatura Kelvin di `frei0r.colgate` vengono mappati da e verso Color grading di Shrimply con fotogrammi chiave. |
| Saturazione, spostamento tonalità, luminosità, contrasto e `avfilter.eq` | Supportato | Supportato | Mappati da e verso Correzione colore con fotogrammi chiave (`avfilter.eq`, `frei0r.hueshift0r`, `brightness`). |
| LUT 3D (`avfilter.lut3d`) | Supportato | Supportato | Trasferisce direttamente il percorso del file LUT. |
| Inverti, specchio / capovolgi, pixelatura, vignettatura, nitidezza, bicromia, posterizza, soglia, bagliore, rilievo, rilevamento bordi, caleidoscopio, distorsione lente, aberrazione cromatica, glitch, rumore / grana, dithering | Approssimato | Approssimato | Mappati da e verso i corrispondenti effetti MLT/`frei0r`/`avfilter` con parametri animati ove supportato. |
| Dissolvenza dal nero o al nero | Supportato | Supportato | Mappati da e verso le dissolvenze in entrata e in uscita della clip (`fade_from_black`, `fade_to_black`). |
| Correzione selettiva del colore, sfocatura radiale/zoom, ombra esterna e altri effetti video | Non importato | Non esportato | Omessi. |

## Maschere degli effetti

| Maschera Kdenlive | Importazione | Esportazione | Note |
| --- | --- | --- | --- |
| Forme alfa rettangolari ed ellittiche (`mask_start-frei0r.alphaspot`) | Approssimato | Approssimato | Trasferisce posizione, dimensione, rotazione, sfumatura, inversione e fotogrammi chiave per tutti i modificatori video raster supportati elencati sopra. |
| Altre forme di maschera, modalità, gruppi nidificati o gruppi con effetti non supportati | Non importato | Non esportato | Omessi. |

## Effetti audio

| Funzionalità audio Kdenlive | Importazione | Esportazione | Note |
| --- | --- | --- | --- |
| Dissolvenza in entrata e in uscita della clip | Supportato | Supportato | Mappata da e verso le dissolvenze audio della clip (`fadein`, `fadeout`). |
| Guadagno costante e volume animato | Supportato | Supportato | Mappati da e verso il modificatore Guadagno in decibel (`volume`) con fotogrammi chiave. |
| Volume / guadagno della traccia | Approssimato | Supportato | Il guadagno costante della traccia viene mappato da e verso `<filter mlt_service="volume">` della traccia. |
| Bilanciamento, filtro passa-basso / passa-alto, intonazione, EQ a 3 bande, compressore, limiter, noise gate, eco, chorus, tremolo, normalizzazione loudness | Approssimato | Approssimato | Mappati da e verso `panner`, `avfilter.lowpass`, `avfilter.highpass`, `rbpitch`, `ladspa.1197`, `avfilter.acompressor`, `avfilter.alimiter`, `avfilter.agate`, `avfilter.aecho`, `avfilter.chorus`, `avfilter.tremolo` e `loudness` con fotogrammi chiave. |
| Riverbero, distorsione e qualsiasi altro effetto audio | Non importato | Non esportato | Omessi. |

## Sottotitoli

| Funzionalità sottotitoli Kdenlive | Importazione | Esportazione | Note |
| --- | --- | --- | --- |
| Sottotitoli sulla sequenza attiva (ASS) | Approssimato | Non esportato | In importazione, tempi, testo, interruzioni di riga e spazi unificatori vengono importati con stile predefinito centrato in basso; le tracce nascoste restano disattivate. Per l'esportazione, salva sottotitoli ASS autonomi tramite [Esporta](../export.md#captions-and-plain-text). |
| Sottotitoli nelle sequenze nidificate e altri formati di sottotitoli | Non importato | Non esportato | Omessi. |

## Quando l'importazione si interrompe

L'importazione non scrive nulla se la struttura del progetto non è valida o se un
effetto supportato o un file allegato necessario è danneggiato. Ciò include un
file di progetto corrotto, una frequenza fotogrammi o una sequenza mancante,
valori non validi in un effetto supportato e un PDF, un'immagine a livelli, un
file di sottotitoli o un file generatore illeggibile.
