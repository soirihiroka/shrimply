# Final Cut Pro

Shrimply importa ed esporta Final Cut Pro XML (`.fcpxml`) e apre inoltre i
pacchetti `.fcpxmld` (seleziona `Info.fcpxml` all'interno del pacchetto se il
selettore di file lo apre come una cartella). In Final Cut Pro, attiva la
timeline e scegli **File → Esporta XML**. Per il formato legacy Final Cut Pro 7
XML (`.xml`, radice `xmeml`), consulta [Adobe Premiere Pro](premiere.md).
Consulta [Interscambio di timeline](../interchange.md#media-handling) per la
gestione dei percorsi dei media e di MKV/WebM.

Vengono trasferite solo le righe **Supportato** e **Approssimato**; tutto il
resto viene omesso.

| Funzionalità di Final Cut Pro | Importazione | Esportazione | Note |
| --- | --- | --- | --- |
| Selezione del progetto | Approssimato | Supportato | L'importazione legge la prima timeline di progetto; l'esportazione scrive la timeline attiva di Shrimply. |
| Nome del progetto, dimensioni del canvas e frequenza fotogrammi | Supportato | Supportato | Qualsiasi frequenza fotogrammi razionale è supportata in entrambe le direzioni. |
| Storyline, clip collegate, corsie e spazi vuoti | Supportato | Supportato | Storyline primaria/secondaria, corsie collegate e spazi vuoti si allineano alla griglia dei fotogrammi. |
| Clip video, immagini fisse e clip audio | Supportato | Supportato | Le clip basate su file mantengono rifilature, split edit, selezione dello stream (`srcID`), stato di abilitazione e percorsi dei media locali. In importazione, i proxy vengono usati come ripiego se i media originali non sono presenti. |
| Clip composte, sincronizzate, multicam e audition | Approssimato | Approssimato | In importazione, le clip composte/sincronizzate vengono appiattite, le multicam usano l'angolazione selezionata e le audition usano la clip attiva. In esportazione, le sequenze ripiegate diventano elementi composti `<ref-clip>` in `<media>`. |
| Adattamento spaziale, trasformazione e ritaglio | Approssimato | Approssimato | Scala, posizione, punto di ancoraggio, rotazione e ritaglio (`adjust-crop`) vengono trasferiti con curve `<keyframeAnimation>` in entrambe le direzioni. |
| Opacità e metodi di fusione | Supportato | Supportato | Opacità statica e con fotogrammi chiave (`adjust-blend`) più tutti i metodi di fusione standard vengono trasferiti in entrambe le direzioni. |
| Retiming (`timeMap`, `conform-rate`) | Approssimato | Approssimato | Velocità costante, riproduzione inversa e fermi immagine si trasferiscono nativamente; le rampe di velocità variabile vengono convertite in fotogrammi chiave di velocità a gradini in importazione e in punti `<timeMap>` campionati in esportazione. |
| Transizioni (`<transition>`) | Approssimato | Approssimato | Le transizioni di taglio e le dissolvenze ai bordi video vengono trasferite sulle storyline (`<spine>`); i tipi di transizione riconosciuti vengono mappati per nome. |
| Volume audio, dissolvenze e bilanciamento | Approssimato | Approssimato | Volume statico e con fotogrammi chiave in dB (`adjust-volume`), `fadeIn`/`fadeOut` e `adjust-panner` statico/con fotogrammi chiave vengono trasferiti in entrambe le direzioni. |
| Filtri video e audio comuni | Approssimato | Approssimato | I modificatori riconosciuti (sfocatura, nitidezza, vignettatura, inverti, bagliore, chroma/luma key, regolazioni/color grading, LUT, specchio, pixelatura, posterizza, soglia, rilievo, rilevamento bordi, distorsione lente, grana pellicola, ombra esterna, EQ, filtro passa-basso/alto, intonazione, compressore, limiter, noise gate, eco, chorus, tremolo, riverbero, distorsione, loudness) vengono trasferiti come effetti `<filter-video>` / `<filter-audio>` con parametri con fotogrammi chiave. Effetti non riconosciuti e modelli Motion vengono omessi. |
| Generatori di colore pieno, barre e rumore | Approssimato | Approssimato | Colore pieno, Barre colore SMPTE / Test Pattern e Rumore bianco vengono trasferiti come clip generatore `<video>`. |
| Titoli | Approssimato | Approssimato | Testo modificabile, famiglia tipografica, dimensione, colore, grassetto/corsivo, allineamento e regolazioni visive vengono trasferiti tramite `<title>`. |
| Sottotitoli | Approssimato | Approssimato | Le tracce di sottotitoli vengono trasferite come elementi `<caption>` con temporizzazione, testo e ruolo linguistico. |
| Marcatori e marcatori di capitolo | Approssimato | Approssimato | I marcatori delle clip si collegano alle clip; i commenti della timeline vengono trasferiti come elementi `<marker>` sulla spine. |
