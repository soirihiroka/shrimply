# Adobe Premiere Pro

Apre un progetto Premiere Pro (`.prproj`) o un'esportazione XML legacy di Final Cut Pro 7
(`.xml`, radice `xmeml`). Per XML, seleziona una sequenza in Premiere Pro e scegli
**File → Esporta → Final Cut Pro XML** (consulta la
[guida all'esportazione XML di Adobe](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html)).
Le esportazioni `xmeml` legacy da altri editor, incluso DaVinci Resolve, seguono le
stesse regole di conversione. Consulta [Importa](../import.md#media-handling-on-import) per la
gestione di MKV e WebM.

Vengono convertite solo le righe **Supportato** e **Approssimato** riportate di seguito;
tutto il resto viene omesso.

| Funzionalità di Premiere Pro | Stato | Risultato |
| --- | --- | --- |
| Selezione della sequenza | Approssimato | Viene importata solo la prima sequenza del file. Esporta una singola sequenza in XML per sceglierne un'altra. |
| Nome del progetto, frequenza fotogrammi e dimensioni dell'area di disegno | Supportato | Presi dalla sequenza. Usa le dimensioni predefinite dell'area di disegno di Shrimply se mancano. |
| Tracce video e audio | Supportato | L'ordine delle tracce e lo stato abilitato/disattivato (muto) vengono preservati. |
| Tracce stereo separate (`.xml`) | Supportato | Le tracce dei canali stereo accoppiati esportate da Premiere vengono ricomposte in una singola traccia. |
| Clip, tagli, spazi vuoti, rifilature e abilitazione delle clip | Supportato | Le clip video, immagine e audio basate su file mantengono l'intervallo sulla sequenza, le rifilature sorgente, la durata e lo stato abilitato/disattivato. |
| Clip sovrapposte | Approssimato | Spostate su tracce adiacenti. |
| Percorsi dei media locali | Supportato | Risolti dal progetto o dall'XML. Il formato nativo `.prproj` ricorre anche ai percorsi relativi memorizzati quando progetto e media vengono spostati insieme. I file offline mantengono i propri percorsi per il ricollegamento. |
| Velocità di riproduzione costante in avanti | Approssimato | Preservata nel formato nativo `.prproj`; omessa in `.xml`. |
| Transizioni | Non importato | Diventano tagli netti. `.xml` recupera le posizioni dei tagli attorno alle transizioni dall'allineamento della transizione. |
| Riproduzione inversa, fermo immagine e rimappatura temporale | Non importato | Omessi. |
| Tracce dati e sottotitoli | Non importato | Omessi. |
| Sequenze nidificate e clip multicamera | Non importato | Omessi. |
| Generatori, titoli e grafica | Non importato | Omessi. |
| Effetti, fotogrammi chiave, marcatori e routing del mixer | Non importato | Omessi. |
