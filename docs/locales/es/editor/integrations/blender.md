# Blender

En escritorio, Shrimply utiliza una instalación local de Blender para
inspeccionar y renderizar archivos `.blend` directamente en la línea de tiempo.
Las fuentes de Blender requieren aprobación antes de inspeccionar o renderizar;
consulta [Confianza de origen](../integrations.md#source-trust).

## Configuración

En macOS, Shrimply comprueba `/Applications/Blender.app/Contents/MacOS/Blender`
de forma predeterminada. Para elegir otra instalación (o configurar Blender en
Linux y Windows), abre **Ajustes → Integraciones**, haz clic en **Elegir…** en
Blender y selecciona el ejecutable de Blender. La versión de Blender
seleccionada debe ser compatible con tu archivo `.blend` (incluidos los archivos
`.blend` comprimidos).

## Usar una escena en la línea de tiempo

Arrastra un archivo `.blend` a una pista de vídeo o elige **Añadir → Importar
contenido multimedia…**. Selecciona el clip para elegir su escena, capa de
visualización, cámara y ajustes de vista previa en el Inspector.
