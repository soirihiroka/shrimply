# Blender

En escritorio, Shrimply utiliza una copia de Blender instalada localmente para leer y
renderizar archivos `.blend`. En macOS, el ejecutable predeterminado es
`/Applications/Blender.app/Contents/MacOS/Blender`. Para utilizar otra instalación,
o configurar Blender en otras plataformas, abre el menú de la aplicación y elige
Configuración → Integraciones. En **Blender**, haz clic en **Elegir…** y selecciona el ejecutable de Blender. Shrimply comprueba el
ejecutable seleccionado y lo recuerda para futuros proyectos.

Blender lee los metadatos del archivo directamente, incluidos los archivos `.blend` comprimidos.
La instalación de Blender configurada debe ser compatible con la versión del archivo. La importación
informa de un error si Blender no puede abrir el archivo.

Después de seleccionar Blender, importa un archivo `.blend` en una pista de vídeo con
Añadir → Importar contenido multimedia…, o arrástralo a la línea de tiempo. Selecciona el
elemento para elegir su escena, capa de visualización, cámara y ajustes de vista previa en el
inspector.

Las fuentes de Blender requieren aprobación antes de inspeccionar metadatos o renderizar.
Consulta [Confianza de fuentes](../integrations.md#source-trust) para conocer los ajustes de confianza de archivos y carpetas.
