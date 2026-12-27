# DaVinci Resolve

Shrimply importa proyectos nativos de DaVinci Resolve (`.drp`, exportados desde
el Gestor de proyectos) y líneas de tiempo (`.drt`, exportadas desde la línea
de tiempo seleccionada). Para mayor fidelidad en efectos, marcadores y
velocidad —o para exportar ediciones de vuelta a DaVinci Resolve— usa
[OpenTimelineIO](otio.md) (`.otio`),
[Final Cut Pro XML](final-cut-pro.md) (`.fcpxml`),
[Final Cut Pro 7 XML](premiere.md) (`.xml`) o
[CMX 3600 EDL](edl.md) (`.edl`). Consulta
[Intercambio de líneas de tiempo](../interchange.md#media-handling) para el
manejo de rutas de medios y MKV/WebM.

## Importación (`.drp` / `.drt`)

Solo se convierten las filas con estado **Compatible** y **Aproximado** que aparecen a continuación; todo lo demás se omite.

| Función de DaVinci Resolve | Estado | Qué obtienes |
| --- | --- | --- |
| Selección de línea de tiempo | Aproximado | Usa la línea de tiempo activa cuando se identifica o, de lo contrario, la primera línea de tiempo. Exporta archivos `.drt` individuales para importar otras líneas de tiempo. |
| Nombre del proyecto, frecuencia de fotogramas y tamaño del lienzo | Compatible | Se toman de la línea de tiempo (si no hay nombre de proyecto, se recurre al nombre del proyecto de Resolve). |
| Pistas de vídeo y audio | Compatible | Se importan en orden. |
| Indicadores de pista (visibilidad, silencio, bloqueo, enrutamiento) | No importado | Omitido. |
| Clips, posiciones de corte, huecos, recortes de origen y activación de clips | Compatible | Se conservan las posiciones relativas al inicio de la línea de tiempo, los recortes de origen, el índice de flujo, la frecuencia de fotogramas del contenido multimedia y el estado activado del clip. |
| Clips superpuestos | Aproximado | Se mueven a pistas adyacentes. |
| Referencias de medios respaldadas por archivos | Compatible | Se resuelven las rutas locales y los archivos sin conexión conservan sus rutas para volver a vincularlos. Los clips sin un origen respaldado por archivo se omiten. |
| Clips compuestos y líneas de tiempo anidadas | Aproximado | Se convierten en secuencias plegadas. Las líneas de tiempo anidadas con una frecuencia de fotogramas o un tamaño de lienzo distinto se ajustan al proyecto contenedor; los clips de duración inferior a un fotograma de salida tras el ajuste se omiten. |
| Transiciones (`Sm2TiTransition`) | Aproximado | Las transiciones de vídeo y audio entre clips contiguos se convierten en las transiciones de corte correspondientes de Shrimply; las transiciones en los bordes se convierten en fundidos de entrada o salida. |
| Subtítulos (`SubtitleTrackVec`) | Aproximado | Los elementos de subtítulos en texto sin formato se importan como subtítulos de Shrimply con el estilo predeterminado; los elementos de subtítulos ilegibles se omiten. |
| Retemporización y cambios de velocidad | No importado | Omitido; los clips se reproducen a velocidad normal. Exporta `.otio` o `.fcpxml` desde Resolve para transferir cambios de velocidad. |
| Efectos, títulos y composiciones de Fusion, y gradaciones de color | No importado | Omitido. |
| Marcadores de clip | No importado | Omitido. Exporta `.otio`, `.fcpxml` o `.xml` desde Resolve para transferir marcadores. |
| Efectos de audio y enrutamiento de Fairlight | No importado | Omitido. |

## Exportación a DaVinci Resolve

Shrimply no escribe bases de datos `.drp` ni `.drt` nativas. Para enviar una
línea de tiempo de Shrimply a DaVinci Resolve, exporta uno de los formatos de
intercambio compatibles con Resolve en **Exportar → Tipo de archivo**:

- **[Final Cut Pro XML](final-cut-pro.md)** (`.fcpxml`) — La mejor fidelidad
  general para fotogramas clave, transformación, recorte, modos de fusión,
  retemporización, títulos, subtítulos y efectos habituales.
- **[Final Cut Pro 7 XML](premiere.md)** (`.xml`) — Buena alternativa para
  líneas de tiempo enteras o NTSC con grupos A/V vinculados y fotogramas clave.
- **[OpenTimelineIO](otio.md)** (`.otio`) — Estructura de edición limpia,
  secuencias plegadas, velocidad constante y marcadores.
- **[CMX 3600 EDL](edl.md)** (`.edl`) — Cortes de una sola pista, disolvencias
  y marcadores para flujos de trabajo de conformado tradicionales.
