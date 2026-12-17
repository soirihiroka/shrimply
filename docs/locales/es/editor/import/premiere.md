# Adobe Premiere Pro

Abre un proyecto de Premiere Pro (`.prproj`) o una exportación heredada de
Final Cut Pro 7 XML (`.xml`, raíz `xmeml`). Para XML, selecciona una secuencia
en Premiere Pro y elige **Archivo → Exportar → Final Cut Pro XML** (consulta la
[guía de exportación XML de Adobe](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html)).
Las exportaciones `xmeml` heredadas de otros editores, incluido DaVinci
Resolve, siguen las mismas reglas de conversión. Consulta
[Importar](../import.md#media-handling-on-import) para el manejo de MKV y WebM.

Solo se convierten las filas **Compatible** y **Aproximado** a continuación;
todo lo demás se omite.

| Función de Premiere Pro | Estado | Qué obtienes |
| --- | --- | --- |
| Selección de secuencia | Aproximado | Solo se importa la primera secuencia del archivo. Exporta una única secuencia a XML para elegir otra. |
| Nombre del proyecto, frecuencia de fotogramas y tamaño del lienzo | Compatible | Se toman de la secuencia. Usa el tamaño de lienzo predeterminado de Shrimply si faltan las dimensiones. |
| Pistas de vídeo y audio | Compatible | Se conservan el orden de las pistas y el estado de activación/silencio. |
| Pistas estéreo separadas (`.xml`) | Compatible | Las pistas de canales estéreo emparejados exportadas por Premiere se vuelven a ensamblar en una sola pista. |
| Clips, cortes, huecos, recortes y activación de clips | Compatible | Los clips de vídeo, imagen y audio respaldados por archivos conservan el rango en la línea de tiempo, los recortes de origen, la duración y el estado de activación/silencio. |
| Clips superpuestos | Aproximado | Se mueven a pistas adyacentes. |
| Rutas multimedia locales | Compatible | Se resuelven desde el proyecto o XML. El formato nativo `.prproj` también recurre a las rutas relativas almacenadas cuando el proyecto y los archivos multimedia se mueven juntos. Los archivos sin conexión conservan sus rutas para volver a vincularlos. |
| Velocidad de reproducción constante hacia adelante | Aproximado | Se conserva en `.prproj` nativo; se omite en `.xml`. |
| Transiciones | No se importa | Se convierten en cortes directos. `.xml` recupera las posiciones de corte alrededor de las transiciones a partir de la alineación de la transición. |
| Velocidad inversa, fotogramas congelados y reasignación de tiempo | No se importa | Se omite. |
| Pistas de datos y subtítulos | No se importa | Se omite. |
| Secuencias anidadas y clips multicámara | No se importa | Se omite. |
| Generadores, títulos y gráficos | No se importa | Se omite. |
| Efectos, fotogramas clave, marcadores y enrutamiento del mezclador | No se importa | Se omite. |
