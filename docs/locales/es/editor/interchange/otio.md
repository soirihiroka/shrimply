# OpenTimelineIO

Shrimply importa y exporta líneas de tiempo `.otio` simples (`Timeline.1` /
`Stack.1`). Al importar, elige el tamaño del lienzo y la frecuencia de
fotogramas en el diálogo de importación (haz coincidir la configuración original
de la secuencia para obtener la temporización más precisa). Consulta
[Intercambio de líneas de tiempo](../interchange.md#media-handling) para el
manejo de rutas de medios y MKV/WebM.

Solo se transfieren las filas **Compatible** y **Aproximado**; todo lo demás se
omite.

| Función de OTIO | Importación | Exportación | Notas |
| --- | --- | --- | --- |
| Nombre del proyecto | Compatible | Compatible | Se guarda como el nombre de la línea de tiempo (al importar, se recurre al nombre del archivo `.otio`). |
| Tamaño del lienzo y frecuencia de fotogramas | No importado | Aproximado | El esquema principal de OTIO no almacena el tamaño del lienzo; la exportación escribe la frecuencia de fotogramas del proyecto en valores `RationalTime.1` y la importación permite elegir el tamaño del lienzo y la frecuencia de fotogramas. |
| Pistas de vídeo y audio | Compatible | Compatible | El orden de las pistas, el estado de activación y los metadatos de ganancia de pista de Shrimply se transfieren en ambas direcciones. |
| Clips, clips desactivados y huecos (`Clip.1`, `Clip.2`, `Gap.1`, `Filler.1`) | Compatible | Compatible | Los cortes, recortes, el estado desactivado y los huecos se transfieren limpiamente. La importación ajusta a la cuadrícula de fotogramas de salida y omite clips de menos de un fotograma. |
| Recortes de origen y código de tiempo multimedia | Compatible | Compatible | Usa `source_range` y `available_range`. |
| Contenido multimedia local (`ExternalReference.1`) | Compatible | Compatible | Admite rutas absolutas, rutas relativas y URL `file:`. Los archivos locales sin conexión conservan sus rutas para volver a vincularlos al importar. |
| Pilas y pistas anidadas | Aproximado | Aproximado | Las secuencias plegadas se transfieren como nodos `Stack.1` anidados con los recortes aplicados. |
| Transiciones (`Transition.1`) | Aproximado | Aproximado | Las disolvencias (`SMPTE_Dissolve`), transiciones con nombre (`Custom_Transition`) y fundidos de borde se transfieren entre clips contiguos o en los bordes de los clips. |
| Velocidad constante, inversión y congelación (`LinearTimeWarp.1`, `FreezeFrame.1`) | Aproximado | Compatible | La velocidad constante, la reproducción inversa y los fotogramas congelados se transfieren mediante efectos temporales estándar de OTIO. |
| Generadores (`GeneratorReference.1`) | Aproximado | Aproximado | Color sólido (`kdenlive:SolidColor`), barras SMPTE (`SMPTEBars`), ruido blanco (`WhiteNoise`) y texto de Shrimply (`shrimply:Text`) se transfieren en ambas direcciones. |
| Marcadores de clip y línea de tiempo (`Marker.2`) | Aproximado | Aproximado | Los marcadores de clip se adjuntan a los clips; los comentarios de línea de tiempo se transfieren como marcadores a nivel de pila con nombres de color. |
| Metadatos de clip de Shrimply | Aproximado | Aproximado | La opacidad estática, el modo de fusión, la ganancia, el panorama y el índice de flujo realizan ida y vuelta mediante `metadata.shrimply`. |
| Transformación, recorte, fotogramas clave, efectos visuales/de audio y subtítulos | No importado | No exportado | Omitido; usa [Final Cut Pro XML](final-cut-pro.md), [Kdenlive](kdenlive.md) o [FCP7 XML](premiere.md) para efectos y fotogramas clave. |
| Paquetes OTIO (`.otioz`, `.otiod`) | No importado | No exportado | Solo archivos `.otio` simples con medios locales separados. |
