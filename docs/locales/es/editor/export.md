# Exportar

Haz clic en **Exportar** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) en la barra superior
para renderizar la línea de tiempo a archivos de vídeo, animación, audio o
subtítulos.

## Líneas de tiempo editables

En el escritorio, elige un formato de línea de tiempo en **Exportar → Tipo de archivo**. Conserva los archivos originales con la línea de tiempo y vuelve a vincularlos si los mueves.

Se exportan los cortes y los enlaces a medios locales. Se omiten los efectos, títulos, subtítulos y secuencias anidadas.

- **Final Cut Pro 7 XML** (`.xml`) — Adobe Premiere Pro, DaVinci Resolve
- **Final Cut Pro XML** (`.fcpxml`) — Final Cut Pro
- **OpenTimelineIO** (`.otio`) — DaVinci Resolve, Kdenlive
- **CMX 3600 EDL** (`.edl`) — Solo cortes de imagen. Activa una sola pista de vídeo. Se omiten el audio y los efectos.

<span id="export-types"></span>

## Vídeo y animación

Todos los códecs de vídeo excepto GIF, PNG animado, PNG, QuickTime Animation y
FFV1 requieren un ancho y alto de lienzo pares (divisibles por 2).

| Códec de vídeo | Contenedores | Codificadores por hardware | Transparencia |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux y Windows), VA-API (AMD e Intel en Linux), VideoToolbox (macOS), MediaCodec (Android), WebCodecs (Web) | No |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux y Windows), WebCodecs (Web) | No |
| VP8 | MKV, WebM, AVI | CPU (más WebCodecs donde sea compatible) | MKV y WebM (escritorio) |
| VP9 | MP4, MKV, WebM, AVI | CPU (más WebCodecs donde sea compatible) | MKV y WebM (escritorio) |
| ProRes | MOV, MKV, AVI | Solo CPU | Perfiles 4444 y 4444 XQ |
| PNG | MOV, MKV, AVI | Solo CPU | Sí |
| QuickTime Animation | MOV | Solo CPU | Sí |
| FFV1 | MP4, MOV, MKV, AVI | Solo CPU | Sí |
| PNG animado | APNG | Solo CPU | Sí |
| GIF | GIF | Solo CPU | Alfa de fondo inferior a `128` |

H.264, H.265 y AV1 también incluyen codificadores por CPU de respaldo en
escritorio, y Android puede recurrir a codificadores MediaCodec por software
cuando el dispositivo los proporciona. En el [editor web](web.md), el diálogo de
exportación valida la resolución y la frecuencia de fotogramas frente a las
capacidades WebCodecs del navegador antes de codificar.

### Exportación de un solo fotograma

Para capturar una imagen PNG fija en el cabezal de reproducción actual sin abrir
el diálogo de Exportar, haz clic derecho en un clip de vídeo o en una pista de
vídeo de la línea de tiempo y elige **Copiar fotograma** o **Guardar fotograma…**.

## Audio

Para exportar directamente clips de audio seleccionados, haz clic derecho sobre
ellos en la línea de tiempo y elige **Exportar audio…**, o elige un formato de
solo audio en el diálogo principal de **Exportar**:

| Códec de audio | Archivos de audio independientes | Contenedores de vídeo |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | Ninguno | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | Ninguno | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16 bits) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

## Subtítulos y texto sin formato

Los contenedores de vídeo pueden incrustar flujos de subtítulos directamente
(`MOV_TEXT` en MP4/MOV, `WebVTT` en WebM, `SubRip` en MKV), o puedes exportar
archivos de subtítulos independientes:

| Formato u opción | Salida |
| --- | --- |
| YTT | Estilo, ubicación, anotaciones ruby e intervalos temporizados de YouTube. |
| ASS | Estilo, ubicación, rotación y apariciones temporizadas (el texto vertical se convierte en horizontal). |
| WebVTT | Énfasis, ruby, temporización interna del bloque, CSS compatible y ubicación (el texto rotado se convierte en horizontal). |
| SRT | Texto y énfasis (ruby se convierte en `base (annotation)`). |
| TXT | Texto sin formato con saltos de línea y líneas en blanco entre bloques. |
| Pistas | Combina las pistas activadas en un solo archivo o exporta `name-track-N.ext` por pista (se omiten los bloques vacíos). |

<span id="command-line-rendering"></span>
Para renderizar desde la terminal sin interfaz gráfica, consulta [CLI](cli.md#render-a-project).
