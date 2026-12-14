# Integrazioni

Shrimply si integra con applicazioni esterne, codec e strumenti per sviluppatori
configurati in **Impostazioni → Integrazioni**:

- **[Blender](integrations/blender.md)** — renderizza scene `.blend` direttamente nella sequenza.
- **[Manim](integrations/manim.md)** — esegue scene Python ManimGL ed espone i parametri nell'ispettore.
- **[Codec non liberi](integrations/nonfree-codecs.md)** — decodifica clip Blackmagic RAW (`.braw`) e RED (`.r3d`).
- **[GitHub Copilot](integrations/copilot.md)** — suggerimenti in linea per espressioni delle proprietà e file Ebi autonomi nella scheda Codice.
- **[CLI](cli.md)** — installa i comandi `shrimply` ed `ebi` nel tuo `PATH`.

## Attendibilità delle sorgenti

I file Blender e Manim possono eseguire codice arbitrario con il tuo account utente.
Shrimply chiede conferma prima di ispezionare o renderizzare un file che non hai approvato.
Le scelte sono **Cancella**, **Considera attendibili N file** e **Considera attendibili N cartelle**.

- **Considera attendibili N file** copre le modifiche successive a quei percorsi esatti.
- **Considera attendibili N cartelle** copre tutto ciò che si trova in quelle cartelle, inclusi i nuovi file.

Le approvazioni sono memorizzate in **Impostazioni → Sorgenti attendibili**, non nel file
di progetto. Lo spostamento di un file fuori da un percorso attendibile attiva nuovamente la richiesta.

L'attendibilità si estende a qualsiasi elemento importato o eseguito da quel file: non si tratta di una sandbox.
Approva solo file che controlli o i cui autori consideri attendibili.

Le scene [Ebi](../ebi/quickstart.md) (`.ebi`) vengono eseguite all'interno del compilatore delimitato
di Ebi e non eseguono programmi esterni arbitrari.
