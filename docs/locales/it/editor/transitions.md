# Transizioni

Le intro e le outro animano l’inizio o la fine di una singola clip (anche sopra tracce
inferiori o trasparenza). Le transizioni di taglio collegano due clip adiacenti sulla stessa
traccia.

![Trascina un angolo superiore verso l’interno per un’intro o un’outro. Fai clic nella parte superiore del taglio per aggiungere una transizione tra clip.](../img/editor-transitions.svg)

## Maniglie e gesti sulla timeline

Sposta il puntatore lungo il bordo superiore di una clip. Compare un mirino agli
angoli e nel punto in cui due clip si incontrano.

1. Trascina verso l’interno dall’angolo in alto a sinistra per un’intro o dall’angolo in alto a destra
   per un’outro. Trascina la maniglia per regolare la durata.
2. Per aggiungere una transizione di taglio, fai clic sulla parte superiore del taglio in cui due clip si toccano.
   Rimuovi prima eventuali intro o outro presenti su quel taglio. Su un taglio vuoto, trascina a sinistra per
   un’outro o a destra per un’intro.
3. Trascina una delle due maniglie esterne per ridimensionare la transizione in modo uniforme su entrambi i lati
   del taglio. Trascina il bordo superiore tra le maniglie per spostare il taglio.
4. Fai clic sull’area ombreggiata sotto le maniglie per ispezionare la transizione.
   Apri **Sorgente** nell’ispettore per riprodurre un’anteprima A/B isolata (che mostra schede A
   e B, riproduzione dei tratti, morphing del testo o indicatori audio A/B).
5. Per rimuovere una transizione, trascina la sua maniglia fino al bordo della clip o al taglio
   finché la durata non raggiunge zero. Non premere <kbd>Delete</kbd>,
   <kbd>Backspace</kbd> o <kbd>D</kbd> mentre una transizione è selezionata, poiché
   le scorciatoie di eliminazione rimuovono la clip stessa.

## Tagli di movimento collegati e scollegati

Sei transizioni visive di taglio (Panoramica a frusta, Crash Zoom, Rotazione, Spinta con rimbalzo, Capovolgimento e
Glitch) sono preset di movimento che offrono un interruttore **Collegato** nell’ispettore:

- Quando Collegato è attivo (impostazione predefinita), la clip uscente e quella entrante condividono
  movimento e curve coordinati.
- Disattiva Collegato per assegnare alla clip uscente e a quella entrante preset di movimento
  e curve differenti (ad esempio facendo uscire la prima ruotando mentre
  la seconda entra rimbalzando).
- Mentre Collegato è disattivo, i menu Uscente ed Entrante elencano solo quei sei
  preset di movimento. Riattiva Collegato per tornare alle dissolvenze standard come
  Dissolvenza incrociata o Tendina.

## Intro e outro visive

Le intro e le outro sono disponibili su tutte le clip visive eccetto gli elementi 3D (`OBJ` e
Gaussian Splatting), i sottotitoli e i commenti. Ogni estremità di una clip mantiene le
proprie impostazioni.

| Clip | Tipi disponibili | Note |
| --- | --- | --- |
| Tutte le clip visive | Dissolvenza, Scorrimento, Scorrimento + Dissolvenza, Frustata, Caduta, Salita, Pop, Zoom + Sfocatura, Accensione TV / Spegnimento TV, Capovolgimento, Glitch, Tendina, Iride, Tendina a orologio, Zoom, Rotazione, Sfocatura, Pixelatura, Dissoluzione, Piega triangolare, Origami, Tendina a scie, Griglia | Pop e Caduta aggiungono molla o rimbalzo; Frustata aggiunge sfocatura direzionale; Zoom + Sfocatura seleziona un punto focale; Griglia rivela con cerchi, quadrati, rombi o esagoni (imposta Intensità direzione su 0% per animare tutte le celle insieme). |
| Clip di testo | Morph | Anima lettera per lettera o parola per parola. |
| Clip Paint | Disegno | Riproduce i tratti con opzioni di sovrapposizione, temporizzazione per lunghezza e comparsa del riempimento. |
| Clip vettoriali (Testo, Forma, Paint, SVG, Immagine vettorizzata) | Scrivi / Cancella scrittura, Crea, Assemblaggio sfaccettature, Coalescenza, Corrente di contorno, Rifrazione morbida, Risoluzione morfologica, Riempimento vivo, Diffusione inversa / Diffusione | Scegli l’ordine Sequenziale o Simultaneo tra i tracciati. |

## Transizioni di taglio e dissolvenze audio

| Categoria | Tipi |
| --- | --- |
| Visivo: standard | Dissolvenza incrociata, Dissolvenza tramite colore, Tendina, Morph, Iride, Tendina a orologio, Dissoluzione, Scorrimento, Spinta, Zoom |
| Visivo: preset di movimento | Panoramica a frusta (direzione, sfocatura di movimento), Crash Zoom (intensità), Rotazione (angolo), Spinta con rimbalzo (direzione), Capovolgimento (prospettiva), Glitch (intensità) |
| Audio: intro e outro | Dissolvenza con curva di interpolazione selezionabile |
| Audio: transizione di taglio | Potenza costante o Lineare |
