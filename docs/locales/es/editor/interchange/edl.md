# CMX 3600 EDL

Shrimply exporta listas de decisión de edición CMX 3600 (`.edl`) para flujos de
trabajo tradicionales de conformado y color. Shrimply no importa archivos
`.edl`. Consulta [Intercambio de líneas de tiempo](../interchange.md#media-handling)
para conocer los requisitos de rutas de medios locales.

## Exportación

Elige **CMX 3600 EDL (`.edl`)** en **Exportar → Tipo de archivo**. Requiere una
única pista de vídeo activada con medios locales, hasta 999 eventos y una
frecuencia de fotogramas de 23,976, 24, 25, 29,97 o 30 fps (código de tiempo sin
omisión de fotogramas por debajo de 24 horas).

| Función de Shrimply | Estado | Qué contiene el EDL |
| --- | --- | --- |
| Pista de vídeo única activada | Compatible | Una pista de vídeo (`V`) con números de evento secuenciales (`001`–`999`). Se rechazan múltiples pistas o pistas de audio; usa `.xml`, `.fcpxml`, `.kdenlive` u `.otio` en su lugar. |
| Cortes, huecos y recortes de origen | Compatible | Códigos de tiempo de entrada/salida de origen y de grabación, además de comentarios `* FROM CLIP NAME:` y URL de archivo `* FROM CLIP:`. |
| Disolvencias de corte | Aproximado | Las transiciones entre clips contiguos se exportan como códigos de edición de disolvencia (`D`) con duración en fotogramas. |
| Velocidad constante hacia adelante | Aproximado | Las velocidades constantes hacia adelante distintas de 1× se exportan como entradas de memoria de movimiento `M2`. Se rechazan la reproducción inversa, los fotogramas congelados y las rampas de velocidad variable. |
| Comentarios de línea de tiempo y marcadores de clip | Aproximado | Se exportan como comentarios `* LOC:` con código de tiempo, nombre de color y texto. |
| Pistas o clips desactivados | No exportado | Se omiten. |
| Pistas de audio, flujos alternativos, transformaciones, opacidad, efectos, generadores, títulos, subtítulos y secuencias plegadas | No exportado | Omitido (o rechazado para flujos alternativos); usa `.fcpxml`, `.xml`, `.kdenlive` u `.otio` para líneas de tiempo más completas. |
