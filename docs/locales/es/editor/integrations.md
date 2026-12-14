# Integraciones

Shrimply se integra con aplicaciones externas, códecs y herramientas de
desarrollo configuradas en **Ajustes → Integraciones**:

- **[Blender](integrations/blender.md)** — renderiza escenas `.blend` directamente en la línea de tiempo.
- **[Manim](integrations/manim.md)** — ejecuta escenas de Python de ManimGL y expone parámetros en el inspector.
- **[Códecs no libres](integrations/nonfree-codecs.md)** — decodifica clips de Blackmagic RAW (`.braw`) y RED (`.r3d`).
- **[GitHub Copilot](integrations/copilot.md)** — sugerencias en línea para expresiones de propiedad y archivos Ebi independientes en la pestaña Código.
- **[CLI](cli.md)** — instala los comandos `shrimply` y `ebi` en tu `PATH`.

## Confianza de origen

Los archivos de Blender y Manim pueden ejecutar código arbitrario con tu cuenta
de usuario. Shrimply pregunta antes de inspeccionar o renderizar un archivo que
no hayas aprobado. Las opciones son **Cancelar**, **Confiar en N archivos** y
**Confiar en N carpetas**.

- **Confiar en N archivos** cubre ediciones posteriores en esas rutas exactas.
- **Confiar en N carpetas** cubre todo lo que se encuentre dentro de esas carpetas, incluidos los archivos nuevos.

Las aprobaciones se guardan en **Ajustes → Fuentes de confianza**, no en el
archivo del proyecto. Mover un archivo fuera de una ruta de confianza vuelve a
activar el aviso.

La confianza se extiende a cualquier cosa que ese archivo importe o ejecute; no
es un entorno aislado. Aprueba únicamente archivos que controles o cuyos
autores sean de tu confianza.

Las escenas de [Ebi](../ebi/quickstart.md) (`.ebi`) se ejecutan dentro del
compilador acotado de Ebi y no ejecutan programas externos arbitrarios.
