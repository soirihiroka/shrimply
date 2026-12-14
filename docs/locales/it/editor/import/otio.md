# OpenTimelineIO

Apri una sequenza `.otio` semplice (`Timeline.1` / `Stack.1`) e scegli le
dimensioni della tela e la frequenza fotogrammi nella finestra di dialogo di
importazione. Fai corrispondere le impostazioni della sequenza originale per
ottenere la temporizzazione più fedele. Consulta
[Importa](../import.md#media-handling-on-import) per la gestione di MKV e WebM.

Vengono convertite solo le righe contrassegnate come **Supportato** e
**Approssimato** riportate di seguito; tutto il resto viene omesso.

| Funzionalità OTIO | Stato | Risultato |
| --- | --- | --- |
| Nome del progetto | Supportato | Ricavato dal nome della sequenza, con ripiego sul nome del file `.otio`. |
| Dimensioni della tela e frequenza fotogrammi | Non importato | Scelte nella finestra di dialogo di importazione (lo schema principale di OTIO non le memorizza). |
| Tracce video e audio | Supportato | L'ordine delle tracce e lo stato di attivazione vengono preservati. I tipi di traccia non supportati vengono saltati. |
| Clip e spazi vuoti (`Clip.1`, `Clip.2`, `Gap.1`, `Filler.1`) | Supportato | Le posizioni di taglio accumulano i tempi sorgente e si arrotondano alla griglia dei fotogrammi di uscita. Le clip più corte di un fotogramma vengono saltate; uno spazio vuoto finale potrebbe non estendere la sequenza. |
| Tagli sorgente e timecode del media | Supportato | Utilizza `source_range`, oppure `available_range` se omesso, sottraendo il timecode iniziale di `available_range`. |
| Media locali (`ExternalReference.1`) | Supportato | Supporta percorsi assoluti, percorsi relativi al file `.otio` e URL `file:`. Utilizza il riferimento multimediale attivo quando ne esistono più di uno. I file locali offline mantengono i propri percorsi per il ricollegamento. |
| Stack e tracce nidificati | Approssimato | Diventano sequenze ripiegate modificabili con i tagli applicati. Riproduce solo il tipo di media corrispondente alla traccia principale. |
| Dissolvenze SMPTE (`Transition.1`) | Approssimato | Diventano dissolvenze incrociate centrate tra clip adiacenti oppure dissolvenze in entrata/uscita ai bordi della clip. Gli offset asimmetrici vengono approssimati e le durate possono essere limitate alle clip adiacenti. |
| Riproduzione a velocità costante (`LinearTimeWarp.1`) | Approssimato | I time warp lineari diversi da zero abilitati su clip basate su file modificano la velocità di riproduzione mantenendo la durata del montaggio. Se ne esistono più di uno su una clip, viene applicato solo l'ultimo. |
| Colore pieno Kdenlive (`GeneratorReference.1`) | Supportato | `kdenlive:SolidColor` su una traccia video diventa uno sfondo a tinta unita di Shrimply. |
| Clip disattivate | Non importato | Preservate come spazi vuoti. |
| Media mancanti, URL remoti, sequenze di immagini e altri generatori | Non importato | Preservati come spazi vuoti. |
| Fermi immagine (velocità zero), rampe di velocità e altri effetti | Non importato | Omessi. |
| Transizioni diverse dalla dissolvenza | Non importato | Diventano stacchi netti. |
| Marcatori e timecode iniziale della sequenza | Non importato | Omessi. |
| Pacchetti OTIO (`.otioz`, `.otiod`) | Non importato | Non accettati; esporta una sequenza `.otio` semplice con file multimediali separati. |
