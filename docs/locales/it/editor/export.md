# Esporta

Fai clic su **Esporta** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) nella barra
superiore per renderizzare la sequenza in file video, animazione, audio o
sottotitoli.

## Timeline modificabili

Sul desktop scegli un formato di timeline in **Esporta → Tipo di file**. Conserva i file sorgente con la timeline e ricollegali se li sposti.

Esporta tagli e collegamenti ai file locali. Effetti, titoli, sottotitoli e sequenze nidificate sono esclusi.

- **Final Cut Pro 7 XML** (`.xml`) — Adobe Premiere Pro, DaVinci Resolve
- **Final Cut Pro XML** (`.fcpxml`) — Final Cut Pro
- **OpenTimelineIO** (`.otio`) — DaVinci Resolve, Kdenlive
- **CMX 3600 EDL** (`.edl`) — Solo tagli video. Attiva una sola traccia video. Audio ed effetti sono esclusi.

<span id="export-types"></span>

## Video e animazione

Tutti i codec video tranne GIF, Animated PNG, PNG, QuickTime Animation e FFV1
richiedono larghezza e altezza dell'area di disegno pari (divisibili per 2).

| Codec video | Contenitori | Codificatori hardware | Trasparenza |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux e Windows), VA-API (AMD e Intel su Linux), VideoToolbox (macOS), MediaCodec (Android), WebCodecs (Web) | No |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux e Windows), WebCodecs (Web) | No |
| VP8 | MKV, WebM, AVI | CPU (più WebCodecs ove supportato) | MKV e WebM (desktop) |
| VP9 | MP4, MKV, WebM, AVI | CPU (più WebCodecs ove supportato) | MKV e WebM (desktop) |
| ProRes | MOV, MKV, AVI | Solo CPU | Profili 4444 e 4444 XQ |
| PNG | MOV, MKV, AVI | Solo CPU | Sì |
| QuickTime Animation | MOV | Solo CPU | Sì |
| FFV1 | MP4, MOV, MKV, AVI | Solo CPU | Sì |
| Animated PNG | APNG | Solo CPU | Sì |
| GIF | GIF | Solo CPU | Alfa dello sfondo inferiore a `128` |

H.264, H.265 e AV1 includono anche codificatori di riserva su CPU su desktop, e
Android può ripiegare su codificatori software MediaCodec quando forniti dal
dispositivo. Nell'[editor Web](web.md), la finestra di esportazione verifica
risoluzione e frequenza fotogrammi rispetto alle capacità WebCodecs del browser
prima della codifica.

### Esportazione di un singolo fotogramma

Per acquisire un'immagine fissa PNG alla testina di riproduzione corrente senza
aprire la finestra Esporta, fai clic destro su una clip video o su una traccia
video nella sequenza e scegli **Copia fotogramma** o **Salva fotogramma…**.

## Audio

Per esportare direttamente le clip audio selezionate, fai clic destro su di esse
nella sequenza e scegli **Esporta audio…**, oppure scegli un formato solo audio
nella finestra principale **Esporta**:

| Codec audio | File audio autonomi | Contenitori video |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | Nessuno | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | Nessuno | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16 bit) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

## Sottotitoli e testo semplice

I contenitori video possono incorporare direttamente flussi di sottotitoli
(`MOV_TEXT` in MP4/MOV, `WebVTT` in WebM, `SubRip` in MKV), oppure puoi
esportare file di sottotitoli autonomi:

| Formato o opzione | Output |
| --- | --- |
| YTT | Stile YouTube, posizionamento, annotazioni ruby e intervalli temporizzati. |
| ASS | Stile, posizionamento, rotazione e apparizioni temporizzate (il testo verticale diventa orizzontale). |
| WebVTT | Enfasi, ruby, temporizzazione interna al cue, CSS supportato e posizionamento (il testo ruotato diventa orizzontale). |
| SRT | Testo ed enfasi (il testo ruby diventa `base (annotation)`). |
| TXT | Testo semplice con interruzioni di riga e righe vuote tra i cue. |
| Tracce | Unisci le tracce abilitate in un unico file o esporta `name-track-N.ext` per traccia (i cue vuoti vengono saltati). |

<span id="command-line-rendering"></span>
Per il rendering headless da terminale, consulta [CLI](cli.md#render-a-project).
