# Documentación de Shrimply

## Editor

<span id="run-shrimply"></span><span id="create-a-project"></span><span id="open-a-project"></span>
- [Instalación](editor/install.md): instala con Flatpak en [Linux](editor/linux.md), Homebrew en [macOS](editor/macos.md), WinGet en [Windows](editor/windows.md), Obtainium en [Android](editor/android.md), o prueba la versión experimental [Web](editor/web.md) en [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) (no recomendada para trabajo real).
- [Espacio de trabajo](editor/index.md): vista previa, Inspector, Bandeja de medios, visores sensibles al contexto y monitorización de niveles de audio.
- [Medios](editor/media.md): formatos compatibles, remuxing de MKV/WebM, clips de Krita, Ebi y 3D, y subtítulos.
- <span id="build-a-timeline"></span>[Línea de tiempo](editor/timeline.md): pistas, barra de herramientas, modos de arrastre, ajuste al pulso, grabación y perfiles de atajos.
- [Transiciones](editor/transitions.md): tiradores superiores, uniones de corte, cortes de movimiento desvinculados y vistas previas de Fuente A/B.
- [Modificadores](editor/effects.md): etapas vectoriales y rasterizadas, máscaras, precálculo de la caché, fotogramas clave y herramientas de pintura.
- <span id="save-and-export"></span>[Exportar](editor/export.md), [Intercambio de líneas de tiempo](editor/interchange.md), [Integraciones](editor/integrations.md) (incluidas [IA local](editor/integrations/local-ai.md) y [Google AI](editor/integrations/google-ai.md)) y [CLI](editor/cli.md).

## Ebi

Ebi (Expression-based Interpreter) es el lenguaje de Shrimply para gráficos en
movimiento procedimentales y expresiones de propiedades.

- [Inicio rápido](ebi/quickstart.md) y [Sintaxis](ebi/syntax.md): [Variables](ebi/variables.md), [Funciones](ebi/functions.md) y [Tipos de datos](ebi/types.md).
- [Diseño](ebi/layout.md): contenedores flexibles, utilidades de estilo, desplazamiento, [Texto](ebi/layout/text.md), [Código](ebi/code.md) y [Matemáticas](ebi/layout/tex.md).
- [Colores y degradados](ebi/graphics.md): mezcla de color perceptual, degradados lineales, [Materiales y efectos](ebi/graphics/materials-and-effects.md), [Texturas](ebi/graphics/textures.md) y [Shaders](ebi/graphics/shaders.md).
- [Elementos](ebi/elements.md) y [Gráficos](ebi/charts.md): trazados, iconos, imágenes, vídeo, cámaras 2D y 3D, y diagramas.
- [Animación](ebi/animation.md), [Expresiones de propiedades](ebi/expressions.md), [CLI de Ebi](ebi/cli.md) y [Configuración del editor](ebi/editor-setup.md).

## Servidores

- [Servidores](servers/index.md): cuándo ejecutar un servidor de colaboración o de inferencia.
- [Servidor de proyectos](servers/project-server.md): proyectos compartidos, historial de revisiones, medios sincronizados y retransmisión de captura en directo.
- [Servidor de cómputo](servers/compute-server.md): voz, OCR, segmentación SAM 2, seguimiento de cámara 3D y generación de vídeo.

## Proyecto

[Contribuir](contributing.md) · [Licencias](licenses.md)
