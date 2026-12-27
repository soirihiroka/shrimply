# IA locale

Shrimply funziona in locale senza alcun servizio IA attivato. Gli strumenti
opzionali per voce, generazione, segmentazione, tracciamento della videocamera e
OCR vengono eseguiti su un [server di calcolo](../../servers/compute-server.md)
self-hosted. Per la generazione video e audio nel cloud senza ospitare un server
GPU, consulta [Google AI](google-ai.md).

## Connettere un server di inferenza

Avvia un [server di calcolo](../../servers/compute-server.md) e aggiungi il suo
URL (ad esempio `http://127.0.0.1:27487`) in **Impostazioni → Server → Server di
inferenza**, quindi seleziona il dispositivo attivo sotto **Calcolo**.

## Parlato e voce

| Strumento | Come usarlo | Backend |
| --- | --- | --- |
| Trascrivi | Fai clic con il pulsante destro su una clip audio o su una traccia audio nella sequenza e scegli **Trascrivi** per generare [sottotitoli](../media.md#captions) sincronizzati. | Server di inferenza (CUDA o CPU) |
| Sintesi vocale | Su una traccia audio, scegli **Aggiungi → Aggiungi clip… → Sintesi vocale**, seleziona un modello e una clip di riferimento opzionale in Effetto, quindi fai clic su **Genera**. | Server di inferenza (CUDA o CPU) |
| Genera parlato | Seleziona le clip di sottotitoli (o fai clic con il pulsante destro su una traccia di sottotitoli) e scegli **Genera parlato** per sintetizzare un audio che corrisponda alla durata di ciascun sottotitolo. | Server di inferenza (CUDA o CPU) |
| Cambio voce | Aggiungi il [modificatore](../effects.md#modifier-catalog) audio Cambio voce a una clip audio e seleziona un modello vocale Pneuma. | Server di inferenza (CUDA o CPU) |

## Generazione video e audio

Su una traccia video o audio, scegli **Aggiungi → Aggiungi clip… → Generazione
video** o **Generazione audio**. Scegli un modello del server di inferenza
(CUDA) nella scheda Effetto dell'Ispettore, inserisci il prompt ed eventuali
clip multimediali di riferimento, quindi fai clic su **Genera** (**Rigenera**
sostituisce la clip generata).

## Segmentazione, tracciamento e OCR

| Strumento | Come usarlo | Backend |
| --- | --- | --- |
| Segment Anything 2 | Aggiungi il [modificatore](../effects.md#three-ways-to-mask) raster Segment Anything 2 (o Riempimento trasparente), posiziona punti di primo piano/sfondo o un riquadro sull'area di anteprima e fai clic su **Analizza**. | Server di inferenza (CUDA o CPU) |
| Tracciamento camera 3D | Su una [scena 3D, un file `.obj` o una clip Gaussian Splatting](../media.md#3d-content), cambia **Sorgente videocamera** da Personalizzata a una traccia visiva, scegli COLMAP o VGGT-SLAM e fai clic su **Analizza**. | Server di inferenza (COLMAP: CUDA/CPU; VGGT-SLAM: CUDA) |
| Selezione testo nell'anteprima | Metti in pausa la riproduzione, fai clic su Selezione testo nella [barra sinistra dell'Anteprima](../index.md#preview-tool-rail) e trascina sul testo nel fotogramma video per copiarlo (<kbd>Ctrl+C</kbd> / <kbd>⌘C</kbd>). | Server di inferenza (CUDA o CPU) |
