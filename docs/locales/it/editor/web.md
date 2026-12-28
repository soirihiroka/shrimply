# Web (Sperimentale)

L'editor web è sperimentale e non è consigliato per lavoro reale. Usa una build nativa per progetti reali.

## Requisiti

- Un browser desktop con WebGPU, WebCodecs e accelerazione hardware abilitati (come Chrome o Edge).

## Apri nel browser

Apri [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) (Tumbleweed) o [dev.shrimply.pages.dev/editor](https://dev.shrimply.pages.dev/editor/) (Dev) per provare Shrimply nel browser senza installare nulla.

Per preferire una GPU dedicata o integrata su un sistema multi-GPU, apri **Impostazioni → Prestazioni**, modifica la preferenza energetica di WebGPU (Alte prestazioni, Predefinito del browser o Basso consumo) e ricarica la scheda.

## Salvataggio dei progetti

- **Questo browser** (predefinito) conserva i progetti nel profilo del browser corrente così da poterli riaprire nelle visite successive. Cancellare i dati del sito rimuove i progetti salvati nel browser.
- **File locale** legge e scrive un file `.shrimp` su disco nei browser che supportano l'accesso nativo ai file.
- **Server di progetti** apre i progetti condivisi quando connesso a un [Server di progetti](../servers/project-server.md) in **Impostazioni → Server → Server di progetto**.

Scegli **Salva come** per scaricare una copia di backup `.shrimp` su disco, e conserva i file multimediali sorgente per poterli ricollegare se cambi browser o computer.

## Funzionalità esclusive per desktop

- Gli strumenti basati su processi esterni ([Blender](integrations/blender.md), [Manim](integrations/manim.md), [Codec non liberi](integrations/nonfree-codecs.md), [GitHub Copilot](integrations/copilot.md), [CLI](cli.md) e **Rimuovi silenzi**) richiedono un'installazione desktop.
- I codificatori video WebCodecs del browser non esportano tracce video trasparenti (usa GIF o APNG per la trasparenza, oppure esporta su desktop).
