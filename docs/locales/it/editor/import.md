# Importa

Su desktop, scegli **Apri progetto** e seleziona un file di progetto o sequenza, quindi
scegli dove salvare il progetto `.shrimp` convertito. Controlla gli avvisi di importazione
e confronta il montaggio convertito con l'originale prima di continuare.

## Formati di progetto supportati

| Editor o formato | File |
| --- | --- |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| Sony / MAGIX VEGAS Pro | `.veg` |

Se il selettore di file mostra un pacchetto `.fcpxmld` come cartella, apri `Info.fcpxml`
al suo interno.

## Gestione dei media durante l'importazione

Mantieni i file multimediali referenziati disponibili ai percorsi indicati nella sequenza di origine. Il salvataggio
del progetto importato scrive i media MKV e WebM rimuxati come MP4 accanto al nuovo
file `.shrimp`. Le clip che condividono una sorgente condividono un unico file MP4. Ricollega i file MKV o
WebM mancanti prima di importare. Gli altri file mancanti restano collegati per poter essere ricollegati in
Shrimply.

Per eseguire il rendering di una sequenza importata dal terminale, aprila prima nell'editor e salvala come `.shrimp`.
Consulta la [CLI](cli.md#render-a-project).

## VEGAS Pro

Apri il file `.veg` originale mantenendo i percorsi relativi dei media. Shrimply importa tracce, tagli, punti di ingresso e uscita e gruppi. I marcatori diventano commenti. Controlla la velocità e le dissolvenze. Prima di importare, esegui in VEGAS il rendering di titoli, media generati, progetti nidificati ed effetti da conservare.
