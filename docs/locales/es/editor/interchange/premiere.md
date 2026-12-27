# Adobe Premiere Pro

Shrimply importa proyectos nativos de Premiere Pro (`.prproj`) y archivos
heredados de Final Cut Pro 7 XML (`.xml`, raíz `xmeml`), y exporta FCP7 XML
(`.xml`) para Premiere Pro. En Premiere Pro, elige **Archivo → Exportar →
Final Cut Pro XML** para exportar una secuencia (consulta la
[guía de exportación XML de Adobe](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html)).
Los archivos `xmeml` heredados de otros editores, incluido DaVinci Resolve,
siguen las mismas reglas. Consulta
[Intercambio de líneas de tiempo](../interchange.md#media-handling) para el
manejo de rutas de medios y MKV/WebM.

## Importación

Solo se convierten las filas **Compatible** y **Aproximado** a continuación;
todo lo demás se omite.

| Función de Premiere Pro | Estado | Qué obtienes |
| --- | --- | --- |
| Selección de secuencia | Aproximado | Solo se importa la primera secuencia del archivo. Exporta una única secuencia a XML para elegir otra. |
| Nombre del proyecto, frecuencia de fotogramas y tamaño del lienzo | Compatible | Se toman de la secuencia. Usa el tamaño de lienzo predeterminado de Shrimply si faltan las dimensiones. |
| Pistas de vídeo y audio | Compatible | Se conservan el orden de las pistas y el estado de activación/silencio. |
| Pistas estéreo separadas (`.xml`) | Compatible | Las pistas de canales estéreo emparejados exportadas por Premiere se vuelven a ensamblar en una sola pista. |
| Clips, cortes, huecos, recortes, índice de flujo y activación de clips | Compatible | Los clips de vídeo, imagen y audio respaldados por archivos conservan el rango en la línea de tiempo, los recortes de origen, la duración, el índice de flujo (`.xml`), los grupos A/V vinculados (`.xml`) y el estado de activación/silencio. |
| Clips superpuestos | Aproximado | Se mueven a pistas adyacentes. |
| Rutas multimedia locales | Compatible | Se resuelven desde el proyecto o XML. El formato nativo `.prproj` también recurre a las rutas relativas almacenadas cuando el proyecto y los archivos multimedia se mueven juntos. Los archivos sin conexión conservan sus rutas para volver a vincularlos. |
| Velocidad constante, inversión y congelación | Aproximado | La velocidad hacia adelante, la reproducción inversa y los fotogramas congelados se importan tanto en `.prproj` como en `.xml` (`Time Remap`). Se omiten las rampas de velocidad variable. |
| Transiciones | Aproximado | Las transiciones de corte (Fundido cruzado, Fundido a través de color, Barrido, Iris, Barrido de reloj, Deslizar, Empuje, Zoom, Giro, Volteo, fundidos cruzados de audio) y los fundidos de borde se aproximan tanto en `.prproj` como en `.xml`. |
| Transformación, recorte, opacidad y modos de fusión (`.xml`) | Aproximado | Movimiento básico (posición, escala, rotación, anclaje), Recortar, Opacidad (incluidos los fotogramas clave) y los modos de fusión `<compositeMode>` se importan desde `.xml`. Se omiten en `.prproj`. |
| Niveles de audio, panorama y filtros habituales (`.xml`) | Aproximado | Niveles de audio, Panorama de audio (incluidos los fotogramas clave) y los filtros de vídeo/audio reconocidos se aproximan desde `.xml`. Se omiten en `.prproj`. |
| Secuencias anidadas, mates de color, barras y títulos de texto (`.xml`) | Aproximado | Los elementos `<sequence>` anidados se convierten en secuencias plegadas; los generadores Mate de color, Barras y Texto se convierten en fondos o clips de texto editables en `.xml`. Se omiten en `.prproj`. |
| Marcadores de secuencia y de clip (`.xml`) | Aproximado | Los marcadores de secuencia se convierten en comentarios con correspondencia de color; los marcadores de clip se adjuntan a los clips en `.xml`. Se omiten en `.prproj`. |
| Clips multicámara, pistas de datos, subtítulos y enrutamiento del mezclador | No importado | Se omite. |

## Exportación

Elige **Final Cut Pro 7 XML (`.xml`)** en **Exportar → Tipo de archivo**.
Requiere una frecuencia de fotogramas entera o NTSC.

| Función de Shrimply | Estado | Qué recibe Premiere Pro |
| --- | --- | --- |
| Configuración de secuencia, pistas, cortes, recortes e índice de flujo | Compatible | Tamaño del lienzo, frecuencia, pistas de vídeo/audio, activación de pistas y clips, grupos A/V vinculados (`<link>`) e índice de flujo `<sourcetrack>`. |
| Velocidad constante, inversión y congelación | Compatible | Se exporta como `Time Remap` (porcentaje `speed` y marca `reverse`). Se omiten las rampas de velocidad variable. |
| Transiciones de corte y fundidos de borde | Aproximado | Las transiciones de corte entre clips contiguos y los fundidos de entrada/salida de clips se exportan como elementos `<transitionitem>`. |
| Transformación, recorte, opacidad y modos de fusión | Aproximado | Movimiento básico (escala, rotación, centro, punto de anclaje), Recortar y Opacidad se exportan con fotogramas clave; los modos de fusión se exportan mediante `<compositeMode>`. |
| Modificadores visuales y de audio | Aproximado | Los modificadores de vídeo reconocidos (desenfoque, enfoque, viñeta, invertir, resplandor, clave de croma/luminancia, corrección/gradación de color, LUT, espejo, pixelar, posterizar, umbral, relieve, detección de bordes, distorsión de lente, grano de película, sombra paralela) y modificadores de audio (filtro paso bajo/alto, tono, EQ, compresor, limitador, puerta de ruido, eco, coro, trémolo, reverberación, distorsión, sonoridad) se exportan como nodos `<filter>` con parámetros con fotogramas clave. |
| Ganancia y panorama de audio | Aproximado | La ganancia combinada de clip y pista se exporta como Niveles de audio (con fotogramas clave); el panorama se exporta como Panorama de audio (con fotogramas clave). |
| Generadores y clips de texto | Aproximado | Color sólido, Patrón de prueba, Ruido blanco y clips de Texto se exportan como elementos `<generatoritem>`. |
| Secuencias plegadas | Aproximado | Se exportan como elementos `<sequence>` anidados dentro de `<clipitem>`. |
| Comentarios de línea de tiempo y marcadores de clip | Aproximado | Se exportan como elementos `<marker>` de secuencia y clip con correspondencia de color. |
| Subtítulos y máscaras de efecto | No exportado | Se omiten; exporta los subtítulos por separado mediante [Exportar](../export.md#captions-and-plain-text). |
