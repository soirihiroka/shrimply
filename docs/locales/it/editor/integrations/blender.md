# Blender

Su desktop, Shrimply utilizza una copia di Blender installata localmente per
leggere ed eseguire il rendering dei file `.blend`. Su macOS, l'eseguibile
predefinito è `/Applications/Blender.app/Contents/MacOS/Blender`. Per usare
un'altra installazione o configurare Blender su altre piattaforme, apri il menu
dell'applicazione e scegli Impostazioni → Integrazioni. Sotto **Blender**, fai
clic su **Scegli…** e seleziona l'eseguibile di Blender. Shrimply verifica
l'eseguibile selezionato e lo memorizza per i progetti futuri.

Blender legge direttamente i metadati del file, inclusi i file `.blend`
compressi. L'installazione di Blender configurata deve supportare la versione
del file. L'importazione segnala un errore se Blender non riesce ad aprire il
file.

Dopo aver selezionato Blender, importa un file `.blend` su una traccia video
tramite Aggiungi → Importa media…, oppure trascinalo sulla sequenza. Seleziona
l'elemento per sceglierne scena, livello di vista, videocamera e impostazioni
di anteprima nell'ispettore.

Le sorgenti Blender richiedono l'approvazione prima dell'ispezione dei metadati
o del rendering. Consulta [Attendibilità delle sorgenti](../integrations.md#source-trust)
per le impostazioni di attendibilità di file e cartelle.
