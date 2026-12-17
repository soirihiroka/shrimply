# Codec non liberi

Le build desktop per Linux, macOS e Windows possono decodificare filmati locali
RED R3D (`.r3d`) e Blackmagic RAW (`.braw`) tramite un processo worker isolato
senza includere SDK proprietari dei fornitori nel binario principale
dell'editor.

## Configurazione per formato

| Formato | Disponibilità | Configurazione |
| --- | --- | --- |
| RED R3D (`.r3d`) | Flatpak Linux x86-64, app macOS Apple Silicon, build Windows x86-64 | Apri **Impostazioni → Integrazioni → Codec non liberi**, leggi il contratto di licenza del fornitore, scarica l'adattatore e le librerie di runtime, quindi attiva la decodifica per le nuove clip. |
| Blackmagic RAW (`.braw`) e build personalizzate | Compilazione da sorgente | Compila il worker e gli adattatori dei fornitori con gli SDK dei fornitori, quindi punta `SHRIMPLY_BRAW_WORKER` o `SHRIMPLY_RED_WORKER` all'eseguibile del worker. Consulta [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) per le versioni degli SDK e i flag di compilazione. |

Per i termini di licenza degli SDK dei fornitori e del runtime, consulta
[Licenze](../../licenses.md#nonfree-sdk-and-codec-terms).
