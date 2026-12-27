# Importar

En escritorio, selecciona **Abrir proyecto**, elige un archivo de proyecto o
línea de tiempo de otro editor de vídeo y selecciona dónde guardar el proyecto
`.shrimp` convertido. Revisa las advertencias de conversión y comprueba la línea
de tiempo frente a la edición original antes de continuar.

## Formatos de proyecto y línea de tiempo compatibles

| Editor o formato | Archivos aceptados |
| --- | --- |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| [VEGAS Pro](import/vegas.md) | `.veg` |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |

Si tu selector de archivos abre un paquete `.fcpxmld` como una carpeta,
selecciona `Info.fcpxml` dentro de él.

## Gestión de medios al importar

Mantén los medios referenciados en las rutas registradas en la línea de tiempo
de origen (o en las mismas carpetas relativas al mover un proyecto entre
equipos). Al guardar, Shrimply copia los flujos de cada fuente MKV o WebM una sola vez junto al proyecto, sin recodificarlos. Usa MP4 cuando es posible y MKV para VP8 y otros formatos que lo necesitan. Puedes volver a vincular los medios que falten más tarde.

Para renderizar una línea de tiempo importada desde el terminal, ábrela y
guárdala primero como `.shrimp` en el editor; consulta la
[CLI](cli.md#render-a-project).
