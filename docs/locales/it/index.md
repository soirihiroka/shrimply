# Documentazione di Shrimply

## Editor

<span id="run-shrimply"></span><span id="create-a-project"></span><span id="open-a-project"></span>
- [Installazione](editor/install.md): installa con Flatpak su [Linux](editor/linux.md), Homebrew su [macOS](editor/macos.md), WinGet su [Windows](editor/windows.md), Obtainium su [Android](editor/android.md), oppure prova la versione sperimentale [Web](editor/web.md) su [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) (non consigliata per lavoro reale).
- [Area di lavoro](editor/index.md): anteprima, Ispettore, Libreria multimediale, strumenti di analisi contestuali e monitoraggio dei livelli audio.
- [Media](editor/media.md): formati supportati, remuxing MKV/WebM, clip Krita, Ebi e 3D, e sottotitoli.
- <span id="build-a-timeline"></span>[Timeline](editor/timeline.md): tracce, barra degli strumenti, modalità di trascinamento, aggancio al ritmo, registrazione e preset di scorciatoie.
- [Transizioni](editor/transitions.md): maniglie superiori, giunzioni di taglio, tagli di movimento scollegati e anteprime Sorgente A/B.
- [Modificatori](editor/effects.md): stadi vettoriali e raster, mascheratura, baking della cache, fotogrammi chiave e strumenti di pittura.
- <span id="save-and-export"></span>[Esporta](editor/export.md), [Interscambio di timeline](editor/interchange.md), [Integrazioni](editor/integrations.md) (incluse [IA locale](editor/integrations/local-ai.md) e [Google AI](editor/integrations/google-ai.md)) e [CLI](editor/cli.md).

## Ebi

Ebi (Expression-based Interpreter) è il linguaggio di Shrimply per la grafica
animata procedurale e le espressioni delle proprietà.

- [Guida rapida](ebi/quickstart.md) e [Sintassi](ebi/syntax.md): [Variabili](ebi/variables.md), [Funzioni](ebi/functions.md) e [Tipi di dati](ebi/types.md).
- [Layout](ebi/layout.md): contenitori flex, utilità di stile, scorrimento, [Testo](ebi/layout/text.md), [Codice](ebi/code.md) e [Matematica](ebi/layout/tex.md).
- [Colori e sfumature](ebi/graphics.md): miscelazione percettiva dei colori, sfumature lineari, [Materiali ed effetti](ebi/graphics/materials-and-effects.md), [Texture](ebi/graphics/textures.md) e [Shader](ebi/graphics/shaders.md).
- [Elementi](ebi/elements.md) e [Grafici](ebi/charts.md): tracciati, icone, immagini, video, videocamere 2D e 3D e diagrammi.
- [Animazione](ebi/animation.md), [Espressioni delle proprietà](ebi/expressions.md), [CLI di Ebi](ebi/cli.md) e [Configurazione dell'editor](ebi/editor-setup.md).

## Server

- [Server](servers/index.md): quando eseguire un server di collaborazione o di inferenza.
- [Server di progetti](servers/project-server.md): progetti condivisi, cronologia delle revisioni, media sincronizzati e relay di acquisizione dal vivo.
- [Server di calcolo](servers/compute-server.md): riconoscimento vocale, OCR, segmentazione SAM 2, tracciamento videocamera 3D e generazione video.

## Progetto

[Contribuire](contributing.md) · [Licenze](licenses.md)
