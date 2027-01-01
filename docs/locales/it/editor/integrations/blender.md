# Blender

Su desktop, Shrimply utilizza un'installazione locale di Blender per ispezionare
ed eseguire il rendering dei file `.blend` direttamente sulla sequenza. Le
sorgenti Blender richiedono l'approvazione prima dell'ispezione o del rendering;
consulta [Attendibilità delle sorgenti](../integrations.md#source-trust).

Le scene Blender funzionano solo nei progetti desktop locali e non sono compatibili con i progetti condivisi di [Project Server](../../servers/project-server.md) o con l'[editor web](../web.md). Poiché Blender viene eseguito localmente e i file `.blend` possono dipendere da texture esterne, librerie collegate e altri file esterni al server di progetto, esegui il rendering delle scene Blender in file multimediali prima di aggiungerle a un progetto condiviso.

## Configurazione

Su macOS, Shrimply controlla `/Applications/Blender.app/Contents/MacOS/Blender`
per impostazione predefinita. Per scegliere un'altra installazione (o
configurare Blender su Linux e Windows), apri **Impostazioni → Integrazioni**,
fai clic su **Scegli...** sotto Blender e seleziona l'eseguibile di Blender. La
versione di Blender selezionata deve supportare il tuo file `.blend` (inclusi i
file `.blend` compressi).

## Usare una scena sulla sequenza

Trascina un file `.blend` su una traccia video oppure scegli **Aggiungi →
Importa media…**. Seleziona la clip per sceglierne scena, livello di vista,
videocamera e impostazioni di anteprima nell'Ispettore.
