# DaVinci Resolve

Abre un proyecto de DaVinci Resolve (`.drp`, exportado desde el Gestor de proyectos) o una línea de tiempo (`.drt`, exportada desde la línea de tiempo seleccionada). Para otras exportaciones de líneas de tiempo desde Resolve, Shrimply también acepta [OpenTimelineIO](otio.md) (`.otio`), [XML de Final Cut Pro](final-cut-pro.md) (`.fcpxml`) y [XML heredado de Final Cut Pro 7](premiere.md) (`.xml`). Consulta [Importar](../import.md#media-handling-on-import) para ver el manejo de MKV y WebM.

Solo se convierten las filas con estado **Compatible** y **Aproximado** que aparecen a continuación; todo lo demás se omite.

| Función de DaVinci Resolve | Estado | Qué obtienes |
| --- | --- | --- |
| Selección de línea de tiempo | Aproximado | Usa la línea de tiempo activa cuando se identifica o, de lo contrario, la primera línea de tiempo. Exporta archivos `.drt` individuales para importar otras líneas de tiempo. |
| Nombre del proyecto, frecuencia de fotogramas y tamaño del lienzo | Compatible | Se toman de la línea de tiempo (si no hay nombre de proyecto, se recurre al nombre del proyecto de Resolve). |
| Pistas de vídeo y audio | Compatible | Se importan en orden. |
| Indicadores de pista (visibilidad, silencio, bloqueo, enrutamiento) | No importado | Omitido. |
| Clips, posiciones de corte, huecos y recortes de origen | Compatible | Se conservan las posiciones relativas al inicio de la línea de tiempo, los recortes de origen, el índice de flujo y la frecuencia de fotogramas del contenido multimedia. |
| Clips superpuestos | Aproximado | Se mueven a pistas adyacentes. |
| Referencias de medios respaldadas por archivos | Compatible | Se resuelven las rutas locales y los archivos sin conexión conservan sus rutas para volver a vincularlos. Los clips sin un origen respaldado por archivo se omiten. |
| Clips compuestos y líneas de tiempo anidadas | Aproximado | Se convierten en secuencias plegadas. Las líneas de tiempo anidadas con una frecuencia de fotogramas o un tamaño de lienzo distinto se ajustan al proyecto contenedor; los clips de duración inferior a un fotograma de salida tras el ajuste se omiten. |
| Retemporización y cambios de velocidad | No importado | Omitido; los clips se reproducen a velocidad normal. |
| Transiciones y elementos de la línea de tiempo que no son clips | No importado | Omitido. |
| Efectos, títulos y composiciones de Fusion, y gradaciones de color | No importado | Omitido. |
| Subtítulos | No importado | Omitido. |
| Marcadores de clip | No importado | Omitido. |
| Efectos de audio y enrutamiento de Fairlight | No importado | Omitido. |
