# OpenTimelineIO

Abre una línea de tiempo `.otio` simple (`Timeline.1` / `Stack.1`) y elige el tamaño
del lienzo y la frecuencia de fotogramas en el diálogo de importación. Haz coincidir la configuración original de la secuencia
para obtener la temporización más precisa. Consulta [Importar](../import.md#media-handling-on-import) para obtener información sobre
el manejo de MKV y WebM.

Solo se convierten las filas marcadas como **Compatible** y **Aproximado** a continuación; todo
lo demás se omite.

| Función de OTIO | Estado | Qué obtienes |
| --- | --- | --- |
| Nombre del proyecto | Compatible | Se toma del nombre de la línea de tiempo y, en su defecto, del nombre del archivo `.otio`. |
| Tamaño del lienzo y frecuencia de fotogramas | No importado | Se eligen en el diálogo de importación (el esquema principal de OTIO no los almacena). |
| Pistas de vídeo y audio | Compatible | Se conservan el orden de las pistas y su estado de activación. Se omiten los tipos de pista no compatibles. |
| Clips y huecos (`Clip.1`, `Clip.2`, `Gap.1`, `Filler.1`) | Compatible | Las posiciones de corte acumulan los tiempos de origen y se redondean a la cuadrícula de fotogramas de salida. Se omiten los clips de menos de un fotograma; un hueco final puede no extender la línea de tiempo. |
| Recortes de origen y código de tiempo multimedia | Compatible | Usa `source_range`, o `available_range` si se omite, restando el código de tiempo inicial de `available_range`. |
| Contenido multimedia local (`ExternalReference.1`) | Compatible | Admite rutas absolutas, rutas relativas al archivo `.otio` y URL `file:`. Usa la referencia multimedia activa cuando existen varias. Los archivos locales sin conexión conservan sus rutas para volver a vincularlos. |
| Pilas y pistas anidadas | Aproximado | Se convierten en secuencias plegadas editables con los recortes aplicados. Solo reproduce el tipo de contenido multimedia que coincide con la pista principal. |
| Disolvencias SMPTE (`Transition.1`) | Aproximado | Se convierten en fundidos cruzados centrados entre clips contiguos, o en fundidos de entrada/salida en los bordes de los clips. Los desplazamientos asimétricos se aproximan y las duraciones pueden ajustarse a los clips adyacentes. |
| Reproducción a velocidad constante (`LinearTimeWarp.1`) | Aproximado | Las deformaciones temporales lineales activadas y distintas de cero en clips respaldados por archivo cambian la velocidad de reproducción manteniendo la duración de edición. Si hay varias en un clip, solo se aplica la última. |
| Color sólido de Kdenlive (`GeneratorReference.1`) | Compatible | `kdenlive:SolidColor` en una pista de vídeo se convierte en un fondo sólido de Shrimply. |
| Clips desactivados | No importado | Se conservan como huecos. |
| Contenido multimedia faltante, URL remotas, secuencias de imágenes y otros generadores | No importado | Se conservan como huecos. |
| Fotogramas congelados (velocidad cero), rampas de velocidad y otros efectos | No importado | Se omiten. |
| Transiciones que no son disolvencias | No importado | Se convierten en cortes directos. |
| Marcadores y código de tiempo inicial de la línea de tiempo | No importado | Se omiten. |
| Paquetes OTIO (`.otioz`, `.otiod`) | No importado | No se aceptan; exporta una línea de tiempo `.otio` simple con archivos multimedia separados. |
