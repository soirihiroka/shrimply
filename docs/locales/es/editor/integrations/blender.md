# Blender

En escritorio, Shrimply utiliza una instalación local de Blender para
inspeccionar y renderizar archivos `.blend` directamente en la línea de tiempo.
Las fuentes de Blender requieren aprobación antes de inspeccionar o renderizar;
consulta [Confianza de origen](../integrations.md#source-trust).

Las escenas de Blender solo funcionan en proyectos locales de escritorio y no son compatibles con proyectos compartidos de [Project Server](../../servers/project-server.md) ni con el [editor web](../web.md). Como Blender se ejecuta localmente y los archivos `.blend` pueden depender de texturas externas, bibliotecas vinculadas y otros archivos fuera del servidor de proyectos, renderiza las escenas de Blender a archivos multimedia antes de añadirlas a un proyecto compartido.

## Configuración

En macOS, Shrimply comprueba `/Applications/Blender.app/Contents/MacOS/Blender`
de forma predeterminada. Para elegir otra instalación (o configurar Blender en
Linux y Windows), abre **Configuración → Integraciones**, haz clic en **Elegir…** en
Blender y selecciona el ejecutable de Blender. La versión de Blender
seleccionada debe ser compatible con tu archivo `.blend` (incluidos los archivos
`.blend` comprimidos).

## Usar una escena en la línea de tiempo

Arrastra un archivo `.blend` a una pista de vídeo o elige **Añadir → Importar
contenido multimedia…**. Selecciona el clip para elegir su escena, capa de
visualización, cámara y ajustes de vista previa en el Inspector.
