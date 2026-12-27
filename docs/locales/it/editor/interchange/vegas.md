# VEGAS Pro

Shrimply importa progetti Sony e MAGIX VEGAS Pro (`.veg`) insieme ai relativi
media di origine. Se hai spostato il progetto da Windows, mantieni i file
multimediali nelle stesse cartelle relative al file `.veg`. Consulta
[Interscambio di timeline](../interchange.md#media-handling) per la gestione
dei percorsi dei media e di MKV/WebM.

## Importazione

Vengono convertite solo le righe **Supportato** e **Approssimato** riportate di
seguito; tutto il resto viene omesso. Per essere convertito, un progetto deve
contenere almeno un evento supportato basato su file.

| Funzionalità di VEGAS Pro | Stato | Cosa ottieni |
| --- | --- | --- |
| Dimensioni dell'area di disegno e frequenza fotogrammi | Supportato | Presi dalle impostazioni del progetto VEGAS; i limiti degli eventi si agganciano alla griglia dei fotogrammi del progetto. |
| Tracce video e audio | Supportato | L'ordine delle tracce e lo stato di silenziamento delle tracce vengono preservati. |
| Eventi sovrapposti sulla stessa traccia | Approssimato | Posizionati su tracce adiacenti. |
| Eventi video, audio e immagini fisse basati su file | Supportato | Tagli, rifilature, riprese attive e gruppi di eventi vengono importati; i canali surround raggruppati condividono una singola clip audio. |
| Velocità di riproduzione e sottoclip invertite | Approssimato | Convertiti; verifica i limiti delle sottoclip con cambio di velocità o invertite rispetto alla sequenza originale. |
| Opacità dell'evento, guadagno e dissolvenze sui bordi | Approssimato | Convertiti; controlla i livelli e le curve di dissolvenza rispetto al mix originale. |
| Marcatori e regioni | Approssimato | Diventano commenti sulla sequenza preservando testo e intervallo. |
| Titoli, media generati e progetti `.veg` nidificati | Non importato | Saltati; esegui il rendering in file multimediali in VEGAS prima della conversione. |
| Pan/crop, movimento traccia, effetti, loop, inviluppi e routing del mixer | Non importato | Omessi; esegui in VEGAS il rendering degli eventi ricchi di effetti prima della conversione. |

## Esportazione

Shrimply non esporta progetti nativi `.veg`. Per trasferire una timeline di
Shrimply in VEGAS Pro, esporta [Final Cut Pro 7 XML](premiere.md) (`.xml`) o
[CMX 3600 EDL](edl.md) (`.edl`), oppure renderizza media intermedi tramite
[Esporta](../export.md).
