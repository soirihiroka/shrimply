# Interscambio di timeline

Shrimply importa file di progetto e di timeline da altri editor video ed
esporta nuovamente timeline modificabili senza decodificare o ricodificare i
tuoi media.

- **Importazione**: Su desktop, scegli **Apri progetto**, seleziona un file di
  progetto o di timeline da un altro editor e scegli dove salvare il progetto
  `.shrimplydb` convertito. Esamina eventuali avvisi di conversione e
  controlla la timeline rispetto al montaggio originale prima di continuare.
- **Esportazione**: Fai clic su **Esporta** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>)
  e scegli un formato di timeline in **Esporta → Tipo di file** per continuare
  il montaggio in un'altra app. Per file renderizzati video, audio o di
  sottotitoli, consulta [Esporta](export.md).

## Editor e formati supportati

Apri una qualsiasi pagina dedicata a un editor o a un formato per tabelle
dettagliate di importazione ed esportazione, regole di conversione esatte e
limitazioni.

| Editor o formato | Importazione | Esportazione |
| --- | --- | --- |
| [Adobe Premiere Pro](interchange/premiere.md) | `.prproj`, FCP7 XML (`.xml`) | FCP7 XML (`.xml`) |
| [Final Cut Pro](interchange/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), FCP7 XML (`.xml`) | `.fcpxml`, FCP7 XML (`.xml`) |
| [DaVinci Resolve](interchange/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` | `.otio`, `.fcpxml`, `.xml`, `.edl` |
| [Kdenlive](interchange/kdenlive.md) | `.kdenlive` | `.kdenlive`, `.otio` |
| [VEGAS Pro](interchange/vegas.md) | `.veg` | Nessuna |
| [OpenTimelineIO](interchange/otio.md) | `.otio` | `.otio` |
| [CMX 3600 EDL](interchange/edl.md) | Nessuna | `.edl` |

Se il selettore di file apre un pacchetto `.fcpxmld` come cartella, seleziona
`Info.fcpxml` al suo interno.

## Matrice delle funzionalità di importazione

| Funzionalità | Premiere (`.prproj`) | FCP7 XML (`.xml`) | Final Cut Pro (`.fcpxml`) | Resolve (`.drp` / `.drt`) | VEGAS (`.veg`) | Kdenlive (`.kdenlive`) | OTIO (`.otio`) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Tracce, tagli, spazi vuoti, rifilature | Supportato | Supportato | Supportato | Supportato | Supportato | Supportato | Supportato |
| Abilitazione tracce / clip | Supportato | Supportato | Supportato | Approssimato | Supportato | Supportato | Supportato |
| Flussi multimediali alternativi | Non importato | Supportato | Supportato | Supportato | Approssimato | Supportato | Approssimato |
| Velocità, riproduzione inversa, fermo immagine | Approssimato | Approssimato | Approssimato | Non importato | Approssimato | Supportato | Approssimato |
| Transizioni di taglio e dissolvenze | Approssimato | Approssimato | Approssimato | Approssimato | Approssimato | Approssimato | Approssimato |
| Trasformazione e ritaglio (con fotogrammi chiave) | Non importato | Approssimato | Approssimato | Non importato | Non importato | Approssimato | Non importato |
| Opacità e metodi di fusione | Non importato | Supportato | Supportato | Non importato | Approssimato | Supportato | Approssimato |
| Effetti visivi e colore | Non importato | Approssimato | Approssimato | Non importato | Non importato | Approssimato | Non importato |
| Guadagno audio, bilanciamento ed effetti | Non importato | Approssimato | Approssimato | Non importato | Approssimato | Approssimato | Approssimato |
| Titoli e generatori | Non importato | Approssimato | Approssimato | Non importato | Non importato | Approssimato | Approssimato |
| Sottotitoli | Non importato | Non importato | Approssimato | Approssimato | Non importato | Approssimato | Non importato |
| Sequenze nidificate / ripiegate | Non importato | Approssimato | Approssimato | Approssimato | Non importato | Approssimato | Approssimato |
| Marcatori e commenti | Non importato | Approssimato | Approssimato | Non importato | Approssimato | Approssimato | Approssimato |

## Matrice delle funzionalità di esportazione

| Funzionalità | FCP7 XML (`.xml`) | Final Cut Pro (`.fcpxml`) | Kdenlive (`.kdenlive`) | OpenTimelineIO (`.otio`) | CMX 3600 EDL (`.edl`) |
| --- | --- | --- | --- | --- | --- |
| Tracce, tagli, spazi vuoti, rifilature | Supportato | Supportato | Supportato | Supportato | Solo una traccia video |
| Abilitazione tracce e clip | Supportato | Supportato | Supportato | Supportato | Solo clip abilitate |
| Flussi multimediali alternativi | Supportato | Supportato | Supportato | Approssimato | Non esportato |
| Velocità, riproduzione inversa, fermo immagine | Supportato | Supportato | Supportato | Supportato | Velocità in avanti (`M2`) |
| Rampe di velocità variabile | Non esportato | Approssimato | Non esportato | Non esportato | Non esportato |
| Transizioni di taglio e dissolvenze | Approssimato | Approssimato | Solo dissolvenze ai bordi | Approssimato | Dissolvenze (`D`) |
| Trasformazione e ritaglio (con fotogrammi chiave) | Approssimato | Approssimato | Approssimato | Non esportato | Non esportato |
| Opacità e metodi di fusione | Supportato | Supportato | Supportato | Approssimato | Non esportato |
| Effetti visivi e colore | Approssimato | Approssimato | Approssimato | Non esportato | Non esportato |
| Guadagno audio, bilanciamento ed effetti | Approssimato | Approssimato | Approssimato | Approssimato | Non esportato |
| Titoli e generatori | Approssimato | Approssimato | Approssimato | Approssimato | Non esportato |
| Sottotitoli | Non esportato | Approssimato | Non esportato | Non esportato | Non esportato |
| Sequenze nidificate / ripiegate | Approssimato | Approssimato | Approssimato | Approssimato | Non esportato |
| Marcatori e commenti | Approssimato | Approssimato | Approssimato | Approssimato | Approssimato (`* LOC:`) |
| Limiti frequenza fotogrammi | Intera o NTSC | Qualsiasi valore razionale | Qualsiasi valore razionale | Qualsiasi valore razionale | 23,976, 24, 25, 29,97, 30 fps |

<span id="media-handling-on-import"></span>

## Gestione dei media

- **In importazione**: Mantieni i media referenziati ai percorsi registrati
  nella timeline di origine (o nelle stesse cartelle relative quando sposti un
  progetto tra computer diversi). Il salvataggio del progetto convertito copia
  i flussi di ogni file MKV o WebM referenziato senza ricodificarli. Shrimply
  usa MP4 quando può preservare tutte le tracce e MKV per VP8 o altri flussi
  che richiedono Matroska. Le clip che condividono una sorgente usano una sola
  copia accanto al nuovo file `.shrimplydb`. Puoi ricollegare i media mancanti
  in Shrimply.
- **In esportazione**: Le timeline esportate rimandano direttamente ai file
  multimediali locali originali, quindi invia i file sorgente insieme alla
  timeline esportata e ricollegali se li sposti. I media collegati/incorporati
  devono essere ricollegati a file locali prima di esportare una timeline.

Per eseguire il rendering di una timeline importata dal terminale, aprila prima
nell'editor e salvala come `.shrimplydb`; consulta la
[CLI](cli.md#render-a-project).
