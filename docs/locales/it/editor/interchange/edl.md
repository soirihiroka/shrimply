# CMX 3600 EDL

Shrimply esporta liste di decisione di montaggio CMX 3600 (`.edl`) per flussi di
lavoro tradizionali di conformazione e color grading. Shrimply non importa file
`.edl`. Consulta [Interscambio di timeline](../interchange.md#media-handling) per
i requisiti dei percorsi dei media locali.

## Esportazione

Scegli **CMX 3600 EDL (`.edl`)** in **Esporta → Tipo di file**. Richiede una
singola traccia video abilitata con media locali, fino a 999 eventi e una
frequenza fotogrammi di 23,976, 24, 25, 29,97 o 30 fps (timecode non-drop sotto
le 24 ore).

| Funzionalità di Shrimply | Stato | Cosa contiene l'EDL |
| --- | --- | --- |
| Traccia video singola abilitata | Supportato | Una traccia video (`V`) con numeri di evento sequenziali (`001`–`999`). Tracce multiple o tracce audio vengono rifiutate: usa invece `.xml`, `.fcpxml`, `.kdenlive` o `.otio`. |
| Tagli, spazi vuoti e rifilature sorgente | Supportato | Timecode di ingresso/uscita sorgente e di registrazione, più i commenti `* FROM CLIP NAME:` e l'URL del file `* FROM CLIP:`. |
| Dissolvenze di taglio | Approssimato | Le transizioni tra clip contigue vengono esportate come codici di modifica di dissolvenza (`D`) con durata in fotogrammi. |
| Velocità costante in avanti | Approssimato | Le velocità costanti in avanti diverse da 1× vengono esportate come voci di memoria di movimento `M2`. Riproduzione inversa, fermi immagine e rampe di velocità variabile vengono rifiutati. |
| Commenti della timeline e marcatori delle clip | Approssimato | Esportati come commenti `* LOC:` con timecode, nome del colore e testo. |
| Tracce o clip disabilitate | Non esportato | Saltate. |
| Tracce audio, flussi alternativi, trasformazioni, opacità, effetti, generatori, titoli, sottotitoli e sequenze ripiegate | Non esportato | Omessi (o rifiutati per flussi alternativi); usa `.fcpxml`, `.xml`, `.kdenlive` o `.otio` per timeline più ricche. |
