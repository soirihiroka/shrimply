# Google AI

Collega una chiave API di Google AI per eseguire clip di Generazione video e
Generazione audio nel cloud senza ospitare un
[server di calcolo](../../servers/compute-server.md) locale. Per voce,
segmentazione, tracciamento camera 3D, OCR e generazione locale self-hosted,
consulta [IA locale](local-ai.md).

## Configurare una chiave API

Apri **Impostazioni → Integrazioni → Google AI** e incolla una chiave API di
Google AI, oppure imposta la variabile d'ambiente `GEMINI_API_KEY` prima di
avviare Shrimply. Una volta configurata una chiave, Shrimply interroga
automaticamente i modelli disponibili di generazione video e audio di Google AI.

## Generazione video e audio

Su una traccia video o audio, scegli **Aggiungi → Aggiungi clip… → Generazione
video** o **Generazione audio**. Scegli un modello Google AI nella scheda
Effetto dell'Ispettore, inserisci il prompt ed eventuali clip multimediali di
riferimento, quindi fai clic su **Genera** (**Rigenera** sostituisce la clip
generata).
