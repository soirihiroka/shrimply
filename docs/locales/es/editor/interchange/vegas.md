# VEGAS Pro

Shrimply importa proyectos de Sony y MAGIX VEGAS Pro (`.veg`) junto con sus
medios de origen. Si moviste el proyecto desde Windows, mantén los archivos
multimedia en las mismas carpetas relativas al archivo `.veg`. Consulta
[Intercambio de líneas de tiempo](../interchange.md#media-handling) para el
manejo de rutas de medios y MKV/WebM.

## Importación

Solo se convierten las filas **Compatible** y **Aproximado** a continuación;
todo lo demás se omite. Un proyecto debe contener al menos un evento compatible
respaldado por archivo para poder convertirse.

| Función de VEGAS Pro | Estado | Qué obtienes |
| --- | --- | --- |
| Tamaño del lienzo y frecuencia de fotogramas | Compatible | Se toman de la configuración del proyecto de VEGAS; los límites de los eventos se ajustan a la cuadrícula de fotogramas del proyecto. |
| Pistas de vídeo y audio | Compatible | Se conservan el orden de las pistas y los estados de silencio de cada pista. |
| Eventos superpuestos en una misma pista | Aproximado | Se colocan en pistas adyacentes. |
| Eventos de vídeo, audio e imagen fija respaldados por archivos | Compatible | Se conservan los cortes, recortes, tomas activas y grupos de eventos; los canales envolventes agrupados comparten un único clip de audio. |
| Velocidad de reproducción y subclips invertidos | Aproximado | Se convierten; verifica los límites de los subclips con cambio de velocidad o invertidos frente a la línea de tiempo original. |
| Opacidad del evento, ganancia y fundidos en los bordes | Aproximado | Se convierten; comprueba los niveles y las curvas de fundido frente a la mezcla original. |
| Marcadores y regiones | Aproximado | Se convierten en comentarios en la línea de tiempo conservando el texto y el rango. |
| Títulos, medios generados y proyectos `.veg` anidados | No importado | Se omiten; renderízalos a archivos multimedia en VEGAS antes de convertir. |
| Panoramización/recorte, movimiento de pista, efectos, bucles, envolventes y enrutamiento del mezclador | No importado | Se omite; renderiza en VEGAS los eventos con muchos efectos antes de convertir. |

## Exportación

Shrimply no exporta proyectos `.veg` nativos. Para llevar una línea de tiempo
de Shrimply a VEGAS Pro, exporta [Final Cut Pro 7 XML](premiere.md) (`.xml`) o
[CMX 3600 EDL](edl.md) (`.edl`), o renderiza medios intermedios mediante
[Exportar](../export.md).
