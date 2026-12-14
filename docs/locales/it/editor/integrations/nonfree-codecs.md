# Codec non liberi

Le build per Linux, macOS e Windows possono aprire clip locali RED R3D (`.r3d`)
e Blackmagic RAW (`.braw`) tramite un processo worker di codec isolato e un
adattatore del fornitore corrispondente. L'editor mantiene il proprio percorso
FFmpeg standard e viene compilato senza gli SDK dei fornitori.

## RED R3D e Blackmagic RAW

| Formato | Disponibilità | Configurazione |
| --- | --- | --- |
| RED R3D (`.r3d`) | Flatpak Linux x86-64, app macOS Apple Silicon, ZIP Windows x86-64 | Viene fornito con il binario del worker. Apri **Impostazioni → Integrazioni → Codec non liberi** per leggere il contratto di licenza per l'utente finale e scaricare l'adattatore e le librerie di runtime, quindi attiva o disattiva la decodifica per le nuove clip. |
| Blackmagic RAW (`.braw`) e build personalizzate | Compilazione da sorgente | Compila il worker e gli adattatori dei fornitori con gli SDK dei fornitori, quindi punta `SHRIMPLY_BRAW_WORKER` o `SHRIMPLY_RED_WORKER` all'eseguibile del worker. Consulta [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) per i flag di compilazione, le versioni degli SDK e i dettagli sul confezionamento. |

## Trasporto dei fotogrammi

Ogni clip RAW aperta viene eseguita nel proprio processo worker. I fotogrammi
RGB48 decodificati sulla CPU vengono trasferiti tramite memoria condivisa
utilizzando campioni iceoryx2 in prestito senza copie aggiuntive. Su Linux, con
l'adattatore CUDA opzionale e un renderer NVIDIA compatibile, le clip RED
possono eseguire la decompressione e il debayering direttamente sulla GPU
tramite CUDA IPC e trasferire i dati a Vulkan.

Per i termini di licenza degli SDK dei fornitori e del runtime, consulta
[Licenze](../../licenses.md#nonfree-sdk-and-codec-terms).
