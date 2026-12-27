# Adobe Premiere Pro

Shrimply importa progetti nativi Premiere Pro (`.prproj`) e file XML legacy
di Final Cut Pro 7 (`.xml`, radice `xmeml`), ed esporta FCP7 XML (`.xml`) per
Premiere Pro. In Premiere Pro, scegli **File → Esporta → Final Cut Pro XML**
per esportare una sequenza (consulta la
[guida all'esportazione XML di Adobe](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html)).
I file `xmeml` legacy provenienti da altri editor, incluso DaVinci Resolve,
seguono le stesse regole. Consulta
[Interscambio di timeline](../interchange.md#media-handling) per la gestione
dei percorsi dei media e di MKV/WebM.

## Importazione

Vengono convertite solo le righe **Supportato** e **Approssimato** riportate di
seguito; tutto il resto viene omesso.

| Funzionalità di Premiere Pro | Stato | Risultato |
| --- | --- | --- |
| Selezione della sequenza | Approssimato | Viene importata solo la prima sequenza del file. Esporta una singola sequenza in XML per sceglierne un'altra. |
| Nome del progetto, frequenza fotogrammi e dimensioni dell'area di disegno | Supportato | Presi dalla sequenza. Usa le dimensioni predefinite dell'area di disegno di Shrimply se mancano. |
| Tracce video e audio | Supportato | L'ordine delle tracce e lo stato abilitato/disattivato (muto) vengono preservati. |
| Tracce stereo separate (`.xml`) | Supportato | Le tracce dei canali stereo accoppiati esportate da Premiere vengono ricomposte in una singola traccia. |
| Clip, tagli, spazi vuoti, rifilature, indice dello stream e abilitazione delle clip | Supportato | Le clip video, immagine e audio basate su file mantengono l'intervallo sulla sequenza, le rifilature sorgente, la durata, l'indice dello stream (`.xml`), i gruppi A/V collegati (`.xml`) e lo stato abilitato/disattivato. |
| Clip sovrapposte | Approssimato | Spostate su tracce adiacenti. |
| Percorsi dei media locali | Supportato | Risolti dal progetto o dall'XML. Il formato nativo `.prproj` ricorre anche ai percorsi relativi memorizzati quando progetto e media vengono spostati insieme. I file offline mantengono i propri percorsi per il ricollegamento. |
| Velocità costante, riproduzione inversa e fermo immagine | Approssimato | La velocità in avanti, la riproduzione inversa e i fermi immagine vengono importati sia in `.prproj` sia in `.xml` (`Time Remap`). Le rampe di velocità variabile vengono omesse. |
| Transizioni | Approssimato | Le transizioni di taglio (Dissolvenza incrociata, Dissolvenza tramite colore, Tendina, Iride, Tendina a orologio, Scorrimento, Spinta, Zoom, Rotazione, Capovolgimento, dissolvenze incrociate audio) e le dissolvenze ai bordi vengono approssimate sia in `.prproj` sia in `.xml`. |
| Trasformazione, ritaglio, opacità e metodi di fusione (`.xml`) | Approssimato | Movimento base (posizione, scala, rotazione, punto di ancoraggio), Ritaglia, Opacità (fotogrammi chiave inclusi) e metodi di fusione `<compositeMode>` vengono importati da `.xml`. Omessi in `.prproj`. |
| Livelli audio, bilanciamento e filtri comuni (`.xml`) | Approssimato | Livelli audio, Bilanciamento audio (fotogrammi chiave inclusi) e i filtri video/audio riconosciuti vengono approssimati da `.xml`. Omessi in `.prproj`. |
| Sequenze nidificate, mascherini colore, barre e titoli di testo (`.xml`) | Approssimato | Gli elementi `<sequence>` nidificati diventano sequenze ripiegate; i generatori Mascherino colore, Barre e Testo diventano sfondi o clip di testo modificabili in `.xml`. Omessi in `.prproj`. |
| Marcatori di sequenza e di clip (`.xml`) | Approssimato | I marcatori di sequenza diventano commenti abbinati per colore; i marcatori di clip vengono allegati alle clip in `.xml`. Omessi in `.prproj`. |
| Clip multicamera, tracce dati, sottotitoli e routing del mixer | Non importato | Omessi. |

## Esportazione

Scegli **Final Cut Pro 7 XML (`.xml`)** in **Esporta → Tipo di file**.
Richiede una frequenza fotogrammi intera o NTSC.

| Funzionalità di Shrimply | Stato | Cosa riceve Premiere Pro |
| --- | --- | --- |
| Impostazioni della sequenza, tracce, tagli, rifilature e indice dello stream | Supportato | Dimensioni dell'area di disegno, frequenza, tracce video/audio, abilitazione di tracce e clip, gruppi A/V collegati (`<link>`) e indice dello stream `<sourcetrack>`. |
| Velocità costante, riproduzione inversa e fermo immagine | Supportato | Esportati come `Time Remap` (percentuale `speed` e flag `reverse`). Le rampe di velocità variabile vengono omesse. |
| Transizioni di taglio e dissolvenze ai bordi | Approssimato | Le transizioni di taglio tra clip contigue e le dissolvenze in entrata/uscita delle clip vengono esportate come elementi `<transitionitem>`. |
| Trasformazione, ritaglio, opacità e metodi di fusione | Approssimato | Movimento base (scala, rotazione, centro, punto di ancoraggio), Ritaglia e Opacità vengono esportati con fotogrammi chiave; i metodi di fusione vengono esportati tramite `<compositeMode>`. |
| Modificatori visivi e audio | Approssimato | I modificatori video riconosciuti (sfocatura, nitidezza, vignettatura, inverti, bagliore, chroma/luma key, correzione colore/color grading, LUT, specchio, pixelatura, posterizza, soglia, rilievo, rilevamento bordi, distorsione lente, grana pellicola, ombra esterna) e i modificatori audio (filtro passa-basso/alto, intonazione, EQ, compressore, limiter, noise gate, eco, chorus, tremolo, riverbero, distorsione, loudness) vengono esportati come nodi `<filter>` con parametri con fotogrammi chiave. |
| Guadagno e bilanciamento audio | Approssimato | Il guadagno combinato di clip e traccia viene esportato come Livelli audio (con fotogrammi chiave); il bilanciamento viene esportato come Bilanciamento audio (con fotogrammi chiave). |
| Generatori e clip di testo | Approssimato | Colore pieno, Test Pattern, Rumore bianco e clip di Testo vengono esportati come elementi `<generatoritem>`. |
| Sequenze ripiegate | Approssimato | Esportate come elementi `<sequence>` nidificati all'interno di `<clipitem>`. |
| Commenti della timeline e marcatori delle clip | Approssimato | Esportati come elementi `<marker>` di sequenza e clip abbinati per colore. |
| Sottotitoli e maschere degli effetti | Non esportato | Omessi; esporta i sottotitoli separatamente tramite [Esporta](../export.md#captions-and-plain-text). |
