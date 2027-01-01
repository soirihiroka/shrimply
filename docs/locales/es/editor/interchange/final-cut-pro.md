# Final Cut Pro

Shrimply importa y exporta XML de Final Cut Pro (`.fcpxml`) y también abre
paquetes `.fcpxmld` (selecciona `Info.fcpxml` dentro del paquete si tu selector
de archivos lo abre como carpeta). En Final Cut Pro, activa la línea de tiempo y
elige **Archivo → Exportar XML**. Para XML heredado de Final Cut Pro 7 (`.xml`,
raíz `xmeml`), consulta [Adobe Premiere Pro](premiere.md). Consulta
[Intercambio de líneas de tiempo](../interchange.md#media-handling) para el
manejo de rutas de medios y MKV/WebM.

Solo se transfieren las filas **Compatible** y **Aproximado**; todo lo demás se
omite.

| Función de Final Cut Pro | Importación | Exportación | Notas |
| --- | --- | --- | --- |
| Selección de proyecto | Aproximado | Compatible | La importación lee la primera línea de tiempo del proyecto; la exportación escribe la línea de tiempo activa de Shrimply. |
| Nombre del proyecto, tamaño del lienzo y frecuencia de fotogramas | Compatible | Compatible | Se admite cualquier tasa de fotogramas racional en ambas direcciones. |
| Argumentos, clips conectados, carriles y huecos | Compatible | Compatible | El argumento principal/secundario, los carriles conectados y los huecos se alinean a la cuadrícula de fotogramas. |
| Clips de vídeo, imagen fija y audio | Compatible | Compatible | Los clips respaldados por archivos conservan recortes, ediciones divididas, selección de flujo (`srcID`), estado activado y rutas de medios locales. Al importar, se usan los proxys como respaldo si faltan los medios originales. |
| Clips compuestos, sincronizados, multicámara y audiciones | Aproximado | Aproximado | Al importar, los clips compuestos/sincronizados se aplanan, los multicámara usan el ángulo seleccionado y las audiciones usan el clip activo. Al exportar, las secuencias plegadas pasan a ser elementos compuestos `<ref-clip>` de `<media>`. |
| Ajuste espacial, transformación y recorte | Aproximado | Aproximado | Escala, posición, anclaje, rotación y recorte (`adjust-crop`) se transfieren con curvas `<keyframeAnimation>` en ambas direcciones. |
| Opacidad y modos de fusión | Compatible | Compatible | La opacidad estática y con fotogramas clave (`adjust-blend`) más todos los modos de fusión estándar se transfieren en ambas direcciones. |
| Retemporización (`timeMap`, `conform-rate`) | Aproximado | Aproximado | La velocidad constante, la reproducción inversa y los fotogramas congelados se transfieren de forma nativa; las rampas de velocidad variable se convierten en fotogramas clave de velocidad escalonados al importar y en puntos `<timeMap>` muestreados al exportar. |
| Transiciones (`<transition>`) | Aproximado | Aproximado | Las transiciones de corte y los fundidos de borde de vídeo se transfieren en los argumentos (`<spine>`); los tipos de transición reconocidos se asignan por nombre. |
| Volumen de audio, fundidos y panorama | Aproximado | Aproximado | El volumen en dB estático y con fotogramas clave (`adjust-volume`), `fadeIn`/`fadeOut` y `adjust-panner` estático/con fotogramas clave se transfieren en ambas direcciones. |
| Filtros habituales de vídeo y audio | Aproximado | Aproximado | Los modificadores reconocidos (desenfoque, enfoque, viñeta, invertir, resplandor, clave de croma/luminancia, ajustes/gradación de color, LUT, espejo, pixelar, posterizar, umbral, relieve, detección de bordes, distorsión de lente, grano de película, sombra paralela, EQ, filtro paso bajo/alto, tono, compresor, limitador, puerta de ruido, eco, coro, trémolo, reverberación, distorsión, sonoridad) se transfieren como efectos `<filter-video>` / `<filter-audio>` con parámetros con fotogramas clave. Se omiten los efectos no reconocidos y las plantillas de Motion. |
| Generadores de color sólido, barras y ruido | Aproximado | Aproximado | Color sólido, Barras de color SMPTE / Patrón de prueba y Ruido blanco se transfieren como clips generadores `<video>`. |
| Títulos | Aproximado | Aproximado | El texto editable, la familia tipográfica, el tamaño, el color, negrita/cursiva, alineación y ajustes visuales se transfieren mediante `<title>`. |
| Subtítulos | Aproximado | Aproximado | Las pistas de subtítulos se transfieren como elementos `<caption>` con temporización, texto y función de idioma. |
| Marcadores y marcadores de capítulo | Aproximado | Aproximado | Los marcadores de clip se adjuntan a los clips; los comentarios de línea de tiempo se transfieren como elementos `<marker>` en el argumento principal. |
