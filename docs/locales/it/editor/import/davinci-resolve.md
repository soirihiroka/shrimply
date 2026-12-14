# DaVinci Resolve

Apri un progetto DaVinci Resolve (`.drp`, esportato dal Project Manager) o una
timeline (`.drt`, esportata dalla timeline selezionata). Per esportazioni
alternative della timeline da Resolve, Shrimply accetta anche
[OpenTimelineIO](otio.md) (`.otio`),
[Final Cut Pro XML](final-cut-pro.md) (`.fcpxml`) e
[Final Cut Pro 7 XML legacy](premiere.md) (`.xml`). Consulta
[Importa](../import.md#media-handling-on-import) per la gestione di MKV e WebM.

Vengono convertite solo le righe **Supportato** e **Approssimato** riportate di
seguito; tutto il resto viene omesso.

| Funzionalità di DaVinci Resolve | Stato | Cosa ottieni |
| --- | --- | --- |
| Selezione della timeline | Approssimato | Usa la timeline attiva quando viene identificata, oppure la prima timeline negli altri casi. Esporta singoli file `.drt` per importare altre timeline. |
| Nome del progetto, frequenza fotogrammi e dimensioni del canvas | Supportato | Ricavati dalla timeline (se assente, il nome del progetto ripiega sul nome del progetto Resolve). |
| Tracce video e audio | Supportato | Importate in ordine. |
| Flag delle tracce (visibilità, muto, blocco, routing) | Non importato | Omesso. |
| Clip, posizioni di taglio, spazi vuoti e ritagli sorgente | Supportato | Vengono preservati le posizioni relative all'inizio della timeline, i ritagli sorgente, l'indice dello stream e la frequenza fotogrammi del file multimediale. |
| Clip sovrapposte | Approssimato | Spostate su tracce adiacenti. |
| Riferimenti multimediali basati su file | Supportato | I percorsi locali vengono risolti e i file offline mantengono i propri percorsi per il ricollegamento. Le clip senza una sorgente basata su file vengono saltate. |
| Clip composte e timeline nidificate | Approssimato | Diventano sequenze ripiegate. Le timeline nidificate con una frequenza fotogrammi o dimensioni del canvas diverse vengono conformate al progetto che le contiene; le clip di durata inferiore a un fotogramma di output dopo la conformazione vengono saltate. |
| Modifiche di velocità e retiming | Non importato | Omesso; le clip vengono riprodotte a velocità normale. |
| Transizioni ed elementi della timeline non clip | Non importato | Omesso. |
| Effetti, titoli e composizioni Fusion e color grading | Non importato | Omesso. |
| Sottotitoli | Non importato | Omesso. |
| Marcatori delle clip | Non importato | Omesso. |
| Effetti audio e routing Fairlight | Non importato | Omesso. |
