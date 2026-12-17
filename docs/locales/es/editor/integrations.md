# Integraciones

Configura aplicaciones externas, backends de IA, decodificadores RAW de cámara
y autocompletado de código en **Ajustes → Integraciones** (para instalar
`shrimply` y `ebi` en tu `PATH`, consulta la [CLI](cli.md)):

- [Blender](integrations/blender.md): renderiza escenas `.blend` directamente en pistas de vídeo y elige escenas, capas de visualización y cámaras en el Inspector.
- [Manim](integrations/manim.md): ejecuta escenas de Python de ManimGL en la línea de tiempo y expone parámetros como controles del Inspector.
- [Códecs no libres](integrations/nonfree-codecs.md): decodifica clips de RED R3D (`.r3d`) y Blackmagic RAW (`.braw`) en escritorio.
- [IA local](integrations/local-ai.md): transcripción y síntesis de voz, conversión de voz, generación de vídeo y audio, segmentación con SAM 2, seguimiento de cámara 3D y OCR en la vista previa mediante un [servidor de inferencia](../servers/compute-server.md) autohospedado.
- [Google AI](integrations/google-ai.md): generación de vídeo y audio en la nube usando una clave de API de Google AI.
- [GitHub Copilot](integrations/copilot.md): autocompletado en línea para [expresiones de propiedades](../ebi/expressions.md) y archivos `.ebi` en el editor de Fuente.

## Confianza de origen

Los archivos de Blender y Manim ejecutan código con tu cuenta de usuario, por
lo que Shrimply solicita aprobación antes de inspeccionar o renderizar una ruta
no confiable:

- **Confiar en N archivos** aprueba esas rutas de archivo exactas en futuras ediciones.
- **Confiar en N carpetas** aprueba todo lo que se encuentre dentro de esas carpetas, incluidos los archivos nuevos.

Las aprobaciones se guardan en **Ajustes → Confianza** (Fuentes de confianza),
no dentro de los archivos de proyecto `.shrimp`; mover un archivo fuera de una
ruta de confianza vuelve a mostrar el aviso. La confianza se aplica a cualquier
cosa que ese archivo importe o ejecute. No es un entorno aislado, así que
aprueba únicamente archivos que controles o en los que confíes.

Las escenas de [Ebi](../ebi/quickstart.md) (`.ebi`) se ejecutan dentro del
intérprete acotado de Ebi sin ejecutar programas externos.
