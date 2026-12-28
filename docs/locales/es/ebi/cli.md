# CLI

El [instalador de la CLI de escritorio](../editor/cli.md) añade tanto `ebi` como
`shrimply`. Ejecuta las herramientas de Ebi directamente con `ebi` o mediante `shrimply ebi`.
El binario independiente `ebi` también es compatible con estas herramientas.

```console
$ shrimply ebi check scene.ebi
$ shrimply ebi watch scene.ebi --output preview.png
$ shrimply ebi render scene.ebi --time 500ms --output frame.png
$ shrimply ebi render deck.ebi --page 2 --output slide-02.png
$ shrimply ebi pages deck.ebi --output slides/
$ shrimply ebi video scene.ebi --output animation.mp4
```

## Scripts y sesiones interactivas

`ebi run FILE` imprime el valor de la expresión final o de un
`return` explícito. Un punto de entrada sin resultado imprime `()`. Usa `ebi run -` para la entrada
estándar o `--json` para obtener un resultado estructurado.

```console
$ printf 'let price = 12\nprice * 3\n' | ebi run -
36
$ ebi repl
```

En el indicador interactivo de Ebi, introduce expresiones o define funciones.

```ebi-repl
> let price = 12
> fn triple(value: Number): Number {
...     return value * 3
... }
> triple(price)
36
```

En el REPL, pulsa Tab para completar nombres de Ebi, miembros y argumentos con nombre.
Usa las teclas de flecha para editar la línea o recuperar el historial de la sesión. Los bloques y
las llamadas abiertos continúan en el indicador `...`. Ctrl-C borra la entrada actual, `.reset`
borra las definiciones de la sesión y Ctrl-D o `.exit` cierra la sesión.
Las importaciones y los recursos se resuelven desde el directorio actual para stdin y el REPL,
y desde el directorio del script para `ebi run FILE`. Ambos subcomandos también funcionan
bajo `shrimply ebi`.

## Subcomandos

* `lint`: analiza sintácticamente y comprueba los tipos del archivo de entrada y sus importaciones, informando
  advertencias de rendimiento estáticas sin cargar recursos de datos ni construir fotogramas.
* `check`: evalúa los valores por completo, valida los contratos visuales y fuerza las
  comprobaciones nativas de geometría.
* `fmt FILE`: imprime el código fuente con formato canónico sin evaluarlo. Usa
  `--check` para salir con código 1 si se necesitan cambios, `--write` para actualizar el archivo
  de forma atómica, o `-` para stdin. Opciones de formato: `--indent-width 2`,
  `--line-width 80`, `--tabs`. Combina `lint`/`check --check-format`
  con `--deny-warnings` para exigir el formato (código `F101`).
* `duration`: calcula la duración exacta de la línea de tiempo sin renderizar. Informa
  `forever` (junto con el prefijo finito) para animaciones indefinidas explícitas.
* `inspect`: exporta en formato JSON las dependencias de código fuente, las entradas reflejadas, los tipos
  y símbolos resueltos, la disposición temporal, la evidencia de verificación y los diagnósticos.
* `render` / `pages` / `video` / `watch`: renderiza un único fotograma (`--time`, `--frame` o `--page` basado en 1), renderiza todas las páginas de la presentación en un directorio de salida (`pages --output DIR`), exporta vídeo MP4 H.264 o vigila los cambios del sistema de archivos y vuelve a renderizar automáticamente. La exportación de vídeo requiere una `--duration` finita para escenas indefinidas.
* `profile`: mide las pasadas de preparación y de fotogramas en frío/caliente sin
  rasterizar ni codificar archivos PNG.

La instalación de escritorio envía los fotogramas de GPU al codificador H.264 de la plataforma
tanto con `ebi video` como con `shrimply ebi video`. El ejecutable independiente compilado
por separado acepta `--ffmpeg PATH` y transmite RGBA al ejecutable
de FFmpeg seleccionado.

## Anulación de entradas reflejadas

Pasa valores JSON tipados a las entradas `reflect(...)` con `--set`. Guarda este ejemplo como `scene.ebi`.

```ebi
let seconds = reflect(2)
wait(seconds * 1s)
```

```console
$ shrimply ebi check scene.ebi --set scene.ebi::seconds=4
```

## Valores predeterminados, opciones y códigos de salida

* Valores predeterminados: `1920×1080`, `30` FPS y `96` DPI (se pueden sobrescribir con
  `--width`, `--height`, `--fps`, `--dpi`).
* `--progress` emite el progreso JSON local de cada fase en stderr sin alterar
  stdout.
* `--warn-operations N` y `--warn-prepare-ms N` ajustan los umbrales de advertencia
  (no los límites de ejecución).
* Código de salida: `0` si tiene éxito, `1` para errores de validación/evaluación o
  advertencias rechazadas por `--deny-warnings`, `2` para argumentos no válidos.
