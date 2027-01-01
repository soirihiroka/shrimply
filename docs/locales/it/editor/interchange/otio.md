# OpenTimelineIO

Shrimply importa ed esporta timeline `.otio` semplici (`Timeline.1` /
`Stack.1`). In importazione, scegli le dimensioni della tela e la frequenza
fotogrammi nella finestra di dialogo di importazione (fai corrispondere le
impostazioni della sequenza originale per ottenere la temporizzazione più
fedele). Consulta [Interscambio di timeline](../interchange.md#media-handling)
per la gestione dei percorsi dei media e di MKV/WebM.

Vengono trasferite solo le righe **Supportato** e **Approssimato**; tutto il
resto viene omesso.

| Funzionalità OTIO | Importazione | Esportazione | Note |
| --- | --- | --- | --- |
| Nome del progetto | Supportato | Supportato | Memorizzato come nome della timeline (in importazione ripiega sul nome del file `.otio`). |
| Dimensioni della tela e frequenza fotogrammi | Non importato | Approssimato | Lo schema principale di OTIO non memorizza le dimensioni della tela; l'esportazione scrive la frequenza fotogrammi del progetto nei valori `RationalTime.1` e l'importazione consente di scegliere dimensioni della tela e frequenza fotogrammi. |
| Tracce video e audio | Supportato | Supportato | Ordine delle tracce, stato di attivazione e metadati del guadagno traccia di Shrimply vengono trasferiti in entrambe le direzioni. |
| Clip, clip disattivate e spazi vuoti (`Clip.1`, `Clip.2`, `Gap.1`, `Filler.1`) | Supportato | Supportato | Tagli, rifilature, stato disattivato e spazi vuoti vengono trasferiti senza problemi. L'importazione si allinea alla griglia dei fotogrammi di uscita e salta le clip più corte di un fotogramma. |
| Tagli sorgente e timecode del media | Supportato | Supportato | Utilizza `source_range` e `available_range`. |
| Media locali (`ExternalReference.1`) | Supportato | Supportato | Supporta percorsi assoluti, percorsi relativi e URL `file:`. I file locali offline mantengono i propri percorsi per il ricollegamento in importazione. |
| Stack e tracce nidificati | Approssimato | Approssimato | Le sequenze ripiegate vengono trasferite come nodi `Stack.1` nidificati con i tagli applicati. |
| Transizioni (`Transition.1`) | Approssimato | Approssimato | Dissolvenze (`SMPTE_Dissolve`), transizioni con nome (`Custom_Transition`) e dissolvenze ai bordi si trasferiscono tra clip contigue o ai bordi delle clip. |
| Velocità costante, riproduzione inversa e fermo immagine (`LinearTimeWarp.1`, `FreezeFrame.1`) | Approssimato | Supportato | Velocità costante, riproduzione inversa e fermi immagine si trasferiscono tramite gli effetti temporali OTIO standard. |
| Generatori (`GeneratorReference.1`) | Approssimato | Approssimato | Colore pieno (`kdenlive:SolidColor`), barre SMPTE (`SMPTEBars`), rumore bianco (`WhiteNoise`) e testo di Shrimply (`shrimply:Text`) si trasferiscono in entrambe le direzioni. |
| Marcatori delle clip e della sequenza (`Marker.2`) | Approssimato | Approssimato | I marcatori sulle clip si collegano alle clip; i commenti della timeline vengono trasferiti come marcatori a livello di stack con nomi di colore. |
| Metadati delle clip di Shrimply | Approssimato | Approssimato | Opacità statica, metodo di fusione, guadagno, bilanciamento e indice dello stream mantengono la corrispondenza bidirezionale tramite `metadata.shrimply`. |
| Trasformazione, ritaglio, fotogrammi chiave, effetti visivi/audio e sottotitoli | Non importato | Non esportato | Omessi; usa [Final Cut Pro XML](final-cut-pro.md), [Kdenlive](kdenlive.md) o [FCP7 XML](premiere.md) per effetti e fotogrammi chiave. |
| Pacchetti OTIO (`.otioz`, `.otiod`) | Non importato | Non esportato | Solo file `.otio` semplici con media locali separati. |
