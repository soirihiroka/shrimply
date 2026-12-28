# Web (Experimental)

El editor web es experimental y no se recomienda para trabajo real. Usa una compilación nativa para proyectos reales.

## Requisitos

- Un navegador de escritorio con WebGPU, WebCodecs y aceleración por hardware activados (como Chrome o Edge).

## Abrir en el navegador

Abre [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) (Tumbleweed) o [dev.shrimply.pages.dev/editor](https://dev.shrimply.pages.dev/editor/) (Dev) para probar Shrimply en tu navegador sin instalar nada.

Para preferir una GPU dedicada o integrada en un sistema con varias GPU, abre **Configuración → Rendimiento**, cambia la preferencia de energía de WebGPU (Alto rendimiento, Predeterminado del navegador o Bajo consumo) y recarga la pestaña.

## Guardar proyectos

- **Este navegador** (predeterminado) guarda los proyectos dentro de tu perfil actual del navegador para que puedas volver a abrirlos en futuras visitas. Borrar los datos del sitio elimina los proyectos guardados en el navegador.
- **Archivo local** lee y escribe un archivo `.shrimp` en el disco en navegadores compatibles con el acceso nativo a archivos.
- **Servidor de proyectos** abre proyectos compartidos cuando te conectas a un [Servidor de proyectos](../servers/project-server.md) en **Configuración → Servidores → Servidores de proyectos**.

Elige **Guardar como** para descargar una copia de seguridad `.shrimp` en el disco, y conserva tus archivos multimedia originales para poder volver a vincularlos si cambias de navegador o de equipo.

## Funciones exclusivas de escritorio

- Las herramientas de procesos externos ([Blender](integrations/blender.md), [Manim](integrations/manim.md), [Códecs no libres](integrations/nonfree-codecs.md), [GitHub Copilot](integrations/copilot.md), [CLI](cli.md) y **Eliminar silencios**) requieren una instalación de escritorio.
- Los codificadores de vídeo WebCodecs del navegador no exportan pistas de vídeo transparentes (usa GIF o APNG para transparencia, o exporta en escritorio).
