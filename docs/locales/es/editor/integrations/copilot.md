# GitHub Copilot

Shrimply puede mostrar sugerencias en línea de GitHub Copilot al editar
[expresiones de propiedades](../../ebi/expressions.md) y archivos `.ebi` en la
pestaña **Fuente** del inspector de clips. Selecciona **Vista previa** para ver
la animación y **Fuente** para volver al código.

## Configuración

1. Abre **Configuración → Integraciones → GitHub Copilot**.
2. Si ves **Instalar**, selecciónalo para descargar el
   [servidor de lenguaje independiente de GitHub Copilot](https://github.com/github/copilot-language-server-release#readme)
   desde npm. Shrimply verifica la descarga y la instala para tu cuenta de
   usuario. Puedes omitir este paso si Shrimply ya encuentra
   `copilot-language-server` en tu `PATH`.
3. Selecciona **Iniciar sesión** e introduce el código de dispositivo que aparece en Shrimply en la
   página de GitHub que se abre.

El instalador es compatible con Linux, macOS y Windows en x64 y ARM64.
Funciona sin necesidad de tener instalados Node.js, npm ni Bun.

Shrimply restaura automáticamente una sesión guardada en inicios posteriores.

## Sugerencias en línea

Usa el interruptor **Sugerencias en línea** en **GitHub Copilot** para activar
o desactivar las sugerencias sin cerrar sesión. Cuando está activado, Shrimply comparte
con GitHub Copilot la expresión activa y el texto de referencia de Ebi pertinente, o el código
fuente del archivo Ebi activo.

Las sugerencias aparecen al final de una línea:

- <kbd>Tab</kbd>: aceptar sugerencia
- <kbd>Esc</kbd>: descartar sugerencia
- <kbd>Ctrl+Mayús+Espacio</kbd>: solicitar una sugerencia manualmente
