# Final Cut Pro

Apri un'esportazione XML di Final Cut Pro (`.fcpxml`) o un bundle
(`.fcpxmld`). Se il selettore di file apre `.fcpxmld` come una cartella,
seleziona `Info.fcpxml` al suo interno. In Final Cut Pro, attiva la timeline e
scegli **File → Esporta XML**. Per il formato legacy Final Cut Pro 7 XML
(`.xml`, radice `xmeml`), consulta [Adobe Premiere Pro](premiere.md). Consulta
[Importa](../import.md#media-handling-on-import) per la gestione di MKV e WebM.

Vengono convertite solo le righe **Supportato** e **Approssimato** riportate di
seguito; tutto il resto viene omesso.

| Funzionalità di Final Cut Pro | Stato | Cosa ottieni |
| --- | --- | --- |
| Selezione del progetto | Approssimato | Viene importata solo la prima timeline di progetto presente nell'esportazione. Esporta un progetto alla volta per ottenere progetti Shrimply separati. |
| Nome del progetto, dimensioni del canvas e frequenza fotogrammi | Supportato | Il nome del progetto proviene dall'elemento project (in assenza, ripiega sul nome del file); le dimensioni del canvas e la frequenza fotogrammi provengono dal formato della sequenza (o dal nome di formato predefinito), ripiegando sui valori predefiniti di Shrimply se assenti. |
| Storyline, clip collegate e spazi vuoti | Supportato | Storyline primaria, storyline secondarie, corsie collegate e spazi vuoti a partire da zero rispetto a `tcStart`. I tagli inferiori al fotogramma vengono allineati alla griglia dei fotogrammi; le modifiche più brevi di un fotogramma vengono saltate. |
| Clip video, immagini fisse e clip audio | Supportato | Le clip basate su file mantengono ritagli, tagli audio sfalsati (split edit), selezione dello stream, stato di abilitazione e raggruppamento video/audio. Le tracce audio vengono separate per corsia e ruolo. |
| Riferimenti ai media e proxy | Supportato | Risolve gli URL `file:` e i percorsi relativi alla cartella XML. Dà priorità ai media originali e ripiega sui proxy quando non è presente un percorso originale. I file locali offline mantengono i propri percorsi per il ricollegamento. |
| Clip composte e sincronizzate | Approssimato | Appiattite in clip modificabili nella timeline. Le regolazioni visive a livello di contenitore vengono omesse. |
| Clip multicam | Approssimato | Appiattite sulle angolazioni selezionate esplicitamente. Le clip senza una selezione esplicita dell'angolazione vengono saltate. |
| Audition | Approssimato | Viene importata solo la clip attiva. |
| Adattamento spaziale e trasformazione | Approssimato | Valori statici per adattamento (fit), riempimento (fill), nessuno (none), scala, posizione, punto di ancoraggio e rotazione sulle clip multimediali. Le animazioni con fotogrammi chiave vengono ridotte a valori statici; le regolazioni su contenitori o titoli vengono omesse. |
| Opacità e metodi di fusione | Approssimato | L'opacità statica sulle clip multimediali viene mantenuta; tutti i metodi di fusione diventano Normale. |
| Volume della clip e canali audio | Approssimato | Il volume statico in dB (incluso il guadagno del contenitore) viene importato; l'audio viene silenziato quando tutti i canali o i ruoli sono disabilitati. Il volume animato viene ridotto a valori statici. |
| Sottotitoli e titoli | Approssimato | Temporizzazione e testo modificabile vengono importati utilizzando lo stile predefinito di Shrimply (sottotitoli raggruppati per ruolo; titoli come clip di testo). I titoli privi di testo vengono saltati. |
| Marcatori e marcatori di capitolo | Approssimato | Diventano commenti con il relativo testo e durata (almeno un fotogramma). |
| Transizioni | Non importato | Diventano tagli netti. |
| Retiming (`timeMap`, `conform-rate`) | Non importato | Omesso. |
| Effetti, maschere, correzioni colore, generatori e modelli Motion | Non importato | Omesso. |
