# Server

Shrimply modifica ed esporta in locale senza alcun server. Due server opzionali
self-hosted, entrambi configurati in **Impostazioni → Server**, aggiungono
l’editing condiviso e l’inferenza GPU remota.

| Server | Sezione impostazioni | Scopo | Porta predefinita | Accesso |
| --- | --- | --- | --- | --- |
| [Server di progetti](project-server.md) | Server di progetto | Progetti condivisi, cronologia delle revisioni, file multimediali sincronizzati e relay di acquisizione dal vivo | `27486` | Nome utente e password |
| [Server di calcolo](compute-server.md) | Server di inferenza | Trascrizione vocale, sintesi vocale, conversione vocale, OCR nell’anteprima, segmentazione SAM 2, tracciamento telecamera 3D e generazione video | `27487` | Nessuno (rete attendibile o proxy) |

## Quale server eseguire

- L’editing locale individuale non richiede alcun server.
- Esegui un [Server di progetti](project-server.md) per collaborare su timeline
  condivise, sincronizzare file multimediali tra macchine o gestire le revisioni
  di progetto dalla [CLI](../editor/cli.md).
- Esegui un [Server di calcolo](compute-server.md) su una macchina Linux x86-64
  (con una GPU NVIDIA per i modelli CUDA, o solo CPU per i modelli supportati) e
  aggiungilo in **Impostazioni → Server → Server di inferenza**. Per generare
  video e audio nel cloud senza ospitare un server, usa una
  [chiave API di Google AI](../editor/integrations/google-ai.md).

Per compilare o eseguire uno dei due server dai sorgenti, consulta
[Sviluppo dei server](development.md).
