# Importa

Su desktop, scegli **Apri progetto**, seleziona un file di progetto o sequenza
da un altro editor video e scegli dove salvare il progetto `.shrimp` convertito.
Esamina eventuali avvisi di conversione e controlla la sequenza rispetto al
montaggio originale prima di continuare.

## Formati di progetto e sequenza supportati

| Editor o formato | File accettati |
| --- | --- |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| [VEGAS Pro](import/vegas.md) | `.veg` |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |

Se il selettore di file apre un pacchetto `.fcpxmld` come cartella, seleziona
`Info.fcpxml` al suo interno.

## Gestione dei media durante l'importazione

Mantieni i media referenziati ai percorsi registrati nella sequenza di origine
(o nelle stesse cartelle relative quando sposti un progetto tra computer
diversi). Il salvataggio del progetto convertito esegue il remux senza perdita
delle sorgenti MKV e WebM referenziate in MP4 accanto al nuovo file `.shrimp`,
condividendo un unico MP4 tra le clip che fanno riferimento alla stessa
sorgente. Ricollega i file MKV o WebM mancanti nell'editor originale prima della
conversione; gli altri file offline mantengono i percorsi salvati in modo da
poterli ricollegare in Shrimply.

Per eseguire il rendering di una sequenza importata dal terminale, aprila prima
nell'editor e salvala come `.shrimp`; consulta la
[CLI](cli.md#render-a-project).
