# Expresiones de propiedades

Usa el botón de código junto a una propiedad del inspector para controlarla con
[Ebi](syntax.md). La expresión recibe el `value` normal o con fotogramas clave
de la propiedad y se evalúa en el tiempo actual del clip; la expresión final
produce el nuevo valor.

```ebi
value + sin(t)
```

Para obtener autocompletado con IA en línea al editar expresiones en el escritorio, consulta la
[integración con GitHub Copilot](../editor/integrations/copilot.md).

## Escribir expresiones

Usa `return` cuando un script se ramifique. Los paréntesis alrededor de las condiciones son opcionales:

```ebi
if t < 1s {
    return value
} else if t < 2s {
    return value * 2
}
value * 3
```

Usa `condition ? yes : no` para elegir un valor; solo se ejecuta la rama seleccionada:

```ebi
t < 1 ? 0 : 100
```

Las expresiones de propiedades admiten operaciones matemáticas, listas, funciones con tipo y variables locales. La construcción de escenas, la programación de animaciones, la lectura de recursos y las importaciones están disponibles al escribir [escenas de Ebi](elements.md).

Usa esta expresión en **Position**. En **[Signals](variables.md#sharing-values-between-clips)**, elige `wave` en **Level source** y ajusta la distancia con **Gain**. Otros clips pueden usar `offset`.

```ebi
sig level = reflect(0.25)
let gain = reflect(100)
export sig offset = level * gain
value + [offset, 0]
```

## Valores de las propiedades

* Los números exponen `value` y `x`.
* Los vectores 2D y 3D exponen `value` como una lista numérica de tamaño fijo y proporcionan
  `x`, `y` y (para 3D) `z`. Devuelve una lista del mismo tamaño.
* Los colores exponen un `Color` y los canales `r`, `g`, `b` y `a` en `0..1`. Devuelve
  un color de Ebi como `Rgb(r, g, b, alpha=0.5)` o `Hsv(120deg, 0.8, 1)`.
* Los booleanos y el texto devuelven `Bool` y `String`. Para una opción discreta, devuelve
  su clave de opción como una cadena.

Suma un vector directamente a una posición animada:

```ebi
value + [0, sin(t * 4) * 20]
```

## Valores del proyecto y tiempo

* `t` es el tiempo de la expresión del clip (`time` y `local_t` son alias). Estos
  valores y `duration` usan el tipo exacto `Duration` de Ebi, que se convierte en
  segundos cuando se usa como `Number`.
* `fps` es la frecuencia de fotogramas efectiva con el tipo exacto `Rate`; multiplicar una
  duración por `fps` da un número de fotogramas.
* `canvas_width` y `canvas_height` indican las dimensiones del lienzo del proyecto.
  `media_width` y `media_height` (alias `source_width` / `source_height`)
  indican las dimensiones de origen o recurren a las del lienzo.
* `seed` es un entero determinista para el elemento y el tiempo actuales.

`frame_index(t, fps)` devuelve el índice del fotograma contenedor.
`timecode(frame, fps, drop_frame=false)` da formato a un fotograma no negativo como código de tiempo
SMPTE, y `timecode_parts` devuelve `{hours, minutes, seconds, frames}`:

```ebi
timecode(frame_index(t, fps), fps, drop_frame=true)
```

## Matemáticas y audio

`sin`, `cos` y `tan` aceptan radianes o un ángulo como `45deg`.
`lerp(a, b, progress)` interpola números o listas numéricas coincidentes. `trunc`
descarta la parte fraccionaria de un número.

`random()` devuelve una muestra determinista en `[-1, 1)`. `shake()` produce
un ruido suave en el tiempo actual; pasa una fase adimensional para controlar su ritmo
y semillas distintas para ejes independientes:

```ebi
let phase = t * 8
value + [shake(phase, 0), shake(phase, 1)] * 12
```

`vol()` devuelve la amplitud pico actual de la mezcla de audio completa en `0..1`.
`vol([0, 2])` selecciona pistas de audio indexadas desde cero. `mouth()` y `mouth([0, 2])`
siguen las mismas reglas de selección de pistas; consulta [Sincronización labial](lip-sync.md).

## Errores

Cuando una expresión está vacía, deshabilitada, falla o devuelve un tipo incorrecto,
Shrimply recurre al valor normal o con fotogramas clave de la propiedad.
