# DaVinci Resolve

Shrimply importa progetti nativi DaVinci Resolve (`.drp`, esportati dal Project
Manager) e timeline (`.drt`, esportate dalla timeline selezionata). Per una
maggiore fedeltà su effetti, marcatori e velocità — oppure per esportare le
modifiche verso DaVinci Resolve — usa [OpenTimelineIO](otio.md) (`.otio`),
[Final Cut Pro XML](final-cut-pro.md) (`.fcpxml`),
[Final Cut Pro 7 XML](premiere.md) (`.xml`) o
[CMX 3600 EDL](edl.md) (`.edl`). Consulta
[Interscambio di timeline](../interchange.md#media-handling) per la gestione
dei percorsi dei media e di MKV/WebM.

## Importazione (`.drp` / `.drt`)

Vengono convertite solo le righe **Supportato** e **Approssimato** riportate di
seguito; tutto il resto viene omesso.

| Funzionalità di DaVinci Resolve | Stato | Cosa ottieni |
| --- | --- | --- |
| Selezione della timeline | Approssimato | Usa la timeline attiva quando viene identificata, oppure la prima timeline negli altri casi. Esporta singoli file `.drt` per importare altre timeline. |
| Nome del progetto, frequenza fotogrammi e dimensioni del canvas | Supportato | Ricavati dalla timeline (se assente, il nome del progetto ripiega sul nome del progetto Resolve). |
| Tracce video e audio | Supportato | Importate in ordine. |
| Flag delle tracce (visibilità, muto, blocco, routing) | Non importato | Omesso. |
| Clip, posizioni di taglio, spazi vuoti, ritagli sorgente e abilitazione delle clip | Supportato | Vengono preservati le posizioni relative all'inizio della timeline, i ritagli sorgente, l'indice dello stream, la frequenza fotogrammi del file multimediale e lo stato di abilitazione della clip. |
| Clip sovrapposte | Approssimato | Spostate su tracce adiacenti. |
| Riferimenti multimediali basati su file | Supportato | I percorsi locali vengono risolti e i file offline mantengono i propri percorsi per il ricollegamento. Le clip senza una sorgente basata su file vengono saltate. |
| Clip composte e timeline nidificate | Approssimato | Diventano sequenze ripiegate. Le timeline nidificate con una frequenza fotogrammi o dimensioni del canvas diverse vengono conformate al progetto che le contiene; le clip di durata inferiore a un fotogramma di output dopo la conformazione vengono saltate. |
| Transizioni (`Sm2TiTransition`) | Approssimato | Le transizioni video e audio tra clip contigue diventano le corrispondenti transizioni di taglio di Shrimply; le transizioni ai bordi diventano dissolvenze in entrata o in uscita. |
| Sottotitoli (`SubtitleTrackVec`) | Approssimato | Gli elementi dei sottotitoli in testo semplice vengono importati come sottotitoli di Shrimply con lo stile predefinito; gli elementi illeggibili vengono saltati. |
| Modifiche di velocità e retiming | Non importato | Omesso; le clip vengono riprodotte a velocità normale. Esporta `.otio` o `.fcpxml` da Resolve per trasferire i cambiamenti di velocità. |
| Effetti, titoli e composizioni Fusion e color grading | Non importato | Omesso. |
| Marcatori delle clip | Non importato | Omesso. Esporta `.otio`, `.fcpxml` o `.xml` da Resolve per trasferire i marcatori. |
| Effetti audio e routing Fairlight | Non importato | Omesso. |

## Esportazione verso DaVinci Resolve

Shrimply non scrive database nativi `.drp` o `.drt`. Per inviare una timeline
di Shrimply a DaVinci Resolve, esporta uno dei formati di interscambio
supportati da Resolve in **Esporta → Tipo di file**:

- **[Final Cut Pro XML](final-cut-pro.md)** (`.fcpxml`) — Migliore fedeltà
  complessiva per fotogrammi chiave, trasformazione, ritaglio, metodi di
  fusione, retiming, titoli, sottotitoli ed effetti comuni.
- **[Final Cut Pro 7 XML](premiere.md)** (`.xml`) — Buona alternativa per
  timeline intere o NTSC con gruppi A/V collegati e fotogrammi chiave.
- **[OpenTimelineIO](otio.md)** (`.otio`) — Struttura di montaggio pulita,
  sequenze ripiegate, velocità costante e marcatori.
- **[CMX 3600 EDL](edl.md)** (`.edl`) — Tagli su traccia singola, dissolvenze
  e marcatori per i flussi di conformazione tradizionali.
