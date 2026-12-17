# Funciones

Asigna a una función parámetros tipados y un tipo de retorno, y luego llámala por su nombre o con la [sintaxis de etiquetas XML](syntax.md#xml-tag-syntax).

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

Las funciones genéricas admiten valores predeterminados para parámetros de tipo (`<T = Data>`) y restricciones (`<T: Numeric>`). Pasa los argumentos de tipo en el orden de declaración o nómbralos, como en `choose<Right = String>(...)`. Los argumentos posicionales preceden a los nombrados. Un argumento de tipo omitido puede seguir infiriéndose o usar su valor predeterminado declarado. Los alias de tipos genéricos también aceptan argumentos nombrados.

## Funciones puras y capacidades

Las funciones son puras por defecto: pueden leer sus argumentos, valores `let` externos inmutables y funciones auxiliares puras, así como mutar variables temporales locales. Leer o escribir estado externo, recibir señales en vivo o realizar lecturas externas requiere capacidades explícitas en la declaración:

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` permite parámetros mutables y escrituras observables.
- `sig` permite parámetros de señal en vivo y retornos de señal.
- `ref` permite leer estado externo mutable o de señal, o recursos externos.

Las capacidades forman parte del tipo de una función (como `fn (value: Number): Number` o `fn<ref> (): Number`), y quien la llama debe permitir todas las capacidades requeridas por las funciones a las que invoca. La función booleana `assert(condition, message=...)` y las consultas de datos de solo lectura son puras.

## Parámetros y retornos de señal

Un parámetro normal muestrea el valor actual en el momento de la llamada. Marca un parámetro y un tipo de retorno con `sig` (y otorga a la función la capacidad `<sig>`) para mantener los valores en vivo:

```ebi
fn<sig> twice(sig value: Number): sig Number {
    return value * 2
}

mut count = 1
sig doubled = twice(count)
let saved = doubled
count = 2
assert(doubled == 4)
assert(saved == 2)
```

Un parámetro `sig` también acepta constantes. Escribe `: sig List<Number>` para devolver una lista en vivo.

## Funciones anónimas

Las funciones anónimas usan la misma sintaxis de parámetros tipados y retorno, y capturan enlaces léxicos:

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## Aplicación parcial

Proporciona uno o más argumentos nombrados a una función de una sola cláusula dejando al menos un argumento obligatorio sin especificar para crear una nueva función con los parámetros restantes. Ebi comprueba los tipos de los argumentos vinculados de inmediato. Una vez que se proporcionan todos los argumentos obligatorios, Ebi llama a la función y rellena los parámetros opcionales omitidos con sus valores predeterminados.

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

Los argumentos vinculados normales se muestrean cuando se crea la función parcial, mientras que los parámetros `sig` vinculados permanecen en vivo. Las funciones parciales pueden pasarse como argumentos, devolverse, almacenarse en registros o listas, o pasarse a [Shaders de GPU](graphics/shaders.md).

## Cláusulas de función con guardas

Una función puede declarar múltiples cláusulas disjuntas seleccionadas mediante literales de cadena o refinamientos numéricos:

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int` es un refinamiento entero de `Number`. Las comparaciones requieren unidades coincidentes (como `Duration <= 1s`). Los dominios de las cláusulas deben ser demostrablemente disjuntos: las cláusulas solapadas producen un error de compilación en lugar de resolverse por orden en el código fuente.

## Documentación de funciones

Coloca líneas de comentario `#` o `##` consecutivas directamente encima de la declaración de una función para documentarla. El servidor de lenguaje renderiza el resumen en Markdown en la información flotante, el autocompletado y la ayuda de firma. Usa `@param` para los parámetros, `@returns` para el resultado y `@example` para los ejemplos:

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

Escribe comentarios de documentación separados encima de las cláusulas de sobrecarga para describir cada cláusula.
