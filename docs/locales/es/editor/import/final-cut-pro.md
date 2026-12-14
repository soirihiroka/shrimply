# Final Cut Pro

Abre una exportación XML de Final Cut Pro (`.fcpxml`) o un paquete (`.fcpxmld`). Si el selector de archivos abre `.fcpxmld` como una carpeta, selecciona `Info.fcpxml` en su interior. En Final Cut Pro, activa la línea de tiempo y elige **Archivo → Exportar XML**. Para XML heredado de Final Cut Pro 7 (`.xml`, raíz `xmeml`), consulta [Adobe Premiere Pro](premiere.md). Consulta [Importar](../import.md#media-handling-on-import) para ver el manejo de MKV y WebM.

Solo se convierten las filas con estado **Compatible** y **Aproximado** que aparecen a continuación; todo lo demás se omite.

| Función de Final Cut Pro | Estado | Qué obtienes |
| --- | --- | --- |
| Selección de proyecto | Aproximado | Solo se importa la línea de tiempo del primer proyecto en la exportación. Exporta un proyecto cada vez para obtener proyectos de Shrimply separados. |
| Nombre del proyecto, tamaño del lienzo y frecuencia de fotogramas | Compatible | El nombre del proyecto procede del elemento de proyecto (o del nombre de archivo si falta); el tamaño del lienzo y la frecuencia de fotogramas proceden del formato de secuencia (o del nombre de formato predefinido), y recurren a los valores predeterminados de Shrimply cuando están ausentes. |
| Argumentos, clips conectados y huecos | Compatible | Argumento principal, argumentos secundarios, carriles conectados y huecos que comienzan en cero desde `tcStart`. Las ediciones subfotograma se ajustan a la cuadrícula de fotogramas; las ediciones de duración inferior a un fotograma se omiten. |
| Clips de vídeo, imagen fija y audio | Compatible | Los clips respaldados por archivos conservan los recortes, las ediciones de audio divididas, la selección de flujo, el estado habilitado y la agrupación de vídeo y audio. Las pistas de audio se separan por carril y función. |
| Referencias de medios y proxies | Compatible | Resuelve las URL `file:` y las rutas relativas a la carpeta del XML. Prefiere los medios originales y recurre a los proxies cuando no hay ninguna ruta original. Los archivos locales sin conexión conservan sus rutas para volver a vincularlos. |
| Clips compuestos y sincronizados | Aproximado | Se aplanan a clips editables en la línea de tiempo. Se omiten los ajustes visuales a nivel de contenedor. |
| Clips multicámara | Aproximado | Se aplanan a los ángulos seleccionados explícitamente. Los clips sin una selección de ángulo explícita se omiten. |
| Audiciones | Aproximado | Solo se importa el clip activo. |
| Ajuste espacial y transformación | Aproximado | Ajuste estático (encajar, rellenar, ninguno), escala, posición, punto de anclaje y rotación en clips multimedia. La animación con fotogramas clave se reduce a valores estáticos; se omiten los ajustes en contenedores o títulos. |
| Opacidad y modos de fusión | Aproximado | Se conserva la opacidad estática en los clips multimedia; todos los modos de fusión pasan a ser Normal. |
| Volumen del clip y canales de audio | Aproximado | Se transfiere el volumen estático en dB (incluida la ganancia del contenedor); el audio se silencia cuando todos los canales o funciones están deshabilitados. El volumen animado se reduce a valores estáticos. |
| Subtítulos y títulos | Aproximado | Se transfieren la sincronización y el texto editable usando el estilo predeterminado de Shrimply (los subtítulos agrupados por función; los títulos como clips de texto). Los títulos sin texto se omiten. |
| Marcadores y marcadores de capítulo | Aproximado | Se convierten en comentarios con su texto y duración (al menos un fotograma). |
| Transiciones | No importado | Se convierten en cortes directos. |
| Retemporización (`timeMap`, `conform-rate`) | No importado | Omitido. |
| Efectos, máscaras, correcciones de color, generadores y plantillas de Motion | No importado | Omitido. |
