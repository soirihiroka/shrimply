# Area di lavoro

Crea un progetto, impostane le dimensioni dell'area di disegno e la frequenza
fotogrammi, e lavora su quattro pannelli: l'Ispettore a sinistra, l'Anteprima al
centro, gli Strumenti di misura (Scopes) a destra e la Sequenza in basso.

![Area di lavoro di Shrimply con il menu Sequenza a sinistra del righello temporale e il Monitor audio a destra](../img/editor-workspace-scopes.svg)

## Controlli della barra superiore

- Mostra o nascondi l'Ispettore a sinistra (<kbd>Ctrl+1</kbd> / <kbd>⌘1</kbd>),
  la Sequenza in basso (<kbd>Ctrl+2</kbd> / <kbd>⌘2</kbd>) e il pannello Scopes
  a destra dai tre pulsanti dei pannelli nella barra superiore.
- Fai clic sul nome del progetto per rinominarlo, sull'icona dei cursori per le
  Impostazioni progetto (Impostazioni, Info e Cronologia), su **Esporta**
  (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) per eseguire il rendering, oppure
  sull'icona del menu per le **Impostazioni** dell'applicazione
  (<kbd>Ctrl+,</kbd> / <kbd>⌘,</kbd>) e le **Scorciatoie** (<kbd>Ctrl+?</kbd> /
  <kbd>⌘?</kbd>).

## Ispettore, Raccolta media e Sorgente

Il pannello sinistro cambia le schede in base alla selezione corrente:

| Selezione | Schede mostrate | Scopo |
| --- | --- | --- |
| Nessuna selezione | Raccolta media | Cerca file di progetto, fai clic su **+** (Importa file… o Nuovo file Ebi), trascina risorse sulle tracce e gestisci la sincronizzazione con il [Server di progetto](../servers/project-server.md). |
| Clip video o audio | Effetto, Sorgente | Regola riproduzione, trasformazioni e [modificatori](effects.md) in Effetto, oppure scorri il file sorgente non rifilato sul proprio orologio in Sorgente senza spostare la testina di riproduzione della sequenza. Fai clic su Info (ⓘ) per i dettagli dei flussi. |
| [Clip Ebi](media.md#ebi-clips) | Effetto, Sorgente (Sorgente / Anteprima) | Effetto mostra gli ingressi [`reflect(...)`](../ebi/variables.md#reflected-inputs) e le connessioni Signals; Sorgente alterna tra l'editor di codice Ebi integrato e un'anteprima isolata della scena. |
| [Clip sottotitoli](media.md#captions) | Testo, Effetto, Sorgente | Modifica testo e direzione di scrittura in Testo, oppure abilita le sovrascritture di Layout e Aspetto in Effetto. |
| [Transizione](transitions.md) | Effetto, Sorgente | Scegli tipo di transizione e curva in Effetto, oppure riproduci una dimostrazione A/B in Sorgente. |
| Traccia o Commento | Traccia / Ispeziona, o Commento | Attiva o disattiva tracce, imposta la lingua della traccia sottotitoli o modifica note sulla sequenza. |

## Barra degli strumenti di anteprima

Lungo il bordo sinistro dell'area di Anteprima:

- Fai clic sul numero di FPS in tempo reale per aprire l'ispettore delle
  prestazioni (tempi dei fotogrammi, Pulisci e Copia JSON).
- Attiva o disattiva le guide dell'area sicura e di allineamento (scorri per
  eseguire lo zoom dell'area di disegno, trascina con il tasto centrale per
  spostare la vista, clic centrale per adattare).
- Quando un [Server di inferenza](../servers/compute-server.md) fornisce OCR,
  metti in pausa la riproduzione e fai clic su Selezione testo per evidenziare e
  copiare testo direttamente dal fotogramma video renderizzato.
- La selezione di una [clip di disegno](effects.md#paint-clips-and-tools)
  aggiunge gli strumenti di disegno vettoriale e onion-skin alla stessa barra.

## Scopes e Monitor audio

Scopes è il pannello di analisi a destra, separato dall'Ispettore. Mettere a
fuoco una clip passa automaticamente Scopes alla vista predefinita per quel tipo
di clip, e il menu in alto consente di scegliere un'altra modalità in qualsiasi
momento:

| Clip selezionata | Modalità predefinita | Modalità disponibili nel menu a discesa |
| --- | --- | --- |
| Clip video o nessuna selezione | Forma d'onda | Forma d'onda e RGB Parade (strumenti colore GPU in tempo reale del fotogramma composito). |
| Clip audio | Spettrogramma | Spettrogramma, Spettro di frequenza, Forma d'onda stereo (Sinistra e Destra), Forma d'onda e RGB Parade. |
| Clip Ebi | Albero degli elementi Ebi | Albero degli elementi in tempo reale sopra e proprietà di stile/layout calcolate sotto, con pulsante di selezione elementi sull'area di disegno (oltre a Forma d'onda e RGB Parade). |

### Misuratore di livello audio in tempo reale

Fai clic destro sull'intestazione a sinistra del righello temporale per aprire il
menu Sequenza. Attiva **Mostra monitor audio** per visualizzare i livelli di
picco stereo in dB sul bordo destro della sequenza.
