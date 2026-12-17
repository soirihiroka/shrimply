# Integrazioni

Configura applicazioni esterne, backend IA, decoder RAW per fotocamere e
completamenti di codice in **Impostazioni → Integrazioni** (per installare
`shrimply` ed `ebi` nel tuo `PATH`, consulta la [CLI](cli.md)):

- [Blender](integrations/blender.md): renderizza scene `.blend` direttamente sulle tracce video e scegli scene, livelli di vista e videocamere nell'Ispettore.
- [Manim](integrations/manim.md): esegue scene Python ManimGL sulla sequenza ed espone i parametri come controlli nell'Ispettore.
- [Codec non liberi](integrations/nonfree-codecs.md): decodifica clip RED R3D (`.r3d`) e Blackmagic RAW (`.braw`) su desktop.
- [IA locale](integrations/local-ai.md): trascrizione e sintesi vocale, conversione della voce, generazione video e audio, segmentazione SAM 2, tracciamento camera 3D e OCR in anteprima tramite un [server di inferenza](../servers/compute-server.md) self-hosted.
- [Google AI](integrations/google-ai.md): generazione video e audio nel cloud utilizzando una chiave API di Google AI.
- [GitHub Copilot](integrations/copilot.md): completamenti in linea per [espressioni delle proprietà](../ebi/expressions.md) e file `.ebi` nell'editor Sorgente.

## Attendibilità delle sorgenti

I file Blender e Manim eseguono codice con il tuo account utente, quindi
Shrimply richiede l'approvazione prima di ispezionare o renderizzare un percorso
non attendibile:

- **Considera attendibili N file** approva quei percorsi di file esatti anche per le modifiche future.
- **Considera attendibili N cartelle** approva tutto ciò che si trova in quelle cartelle, inclusi i file creati successivamente.

Le approvazioni sono memorizzate in **Impostazioni → Attendibilità** (Sorgenti
attendibili), non nei file di progetto `.shrimp`; spostare un file fuori da un
percorso attendibile mostra di nuovo la richiesta. L'attendibilità si applica a
tutto ciò che quel file importa o esegue. Non è una sandbox, quindi approva solo
file che controlli o di cui ti fidi.

Le scene [Ebi](../ebi/quickstart.md) (`.ebi`) vengono eseguite all'interno
dell'interprete delimitato di Ebi senza eseguire programmi esterni.
