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

Los argumentos vinculados normales se muestrean cuando se crea la función parcial, mientras que los parámetros `sig` vinculados permanecen en vivo. Las funciones parciales pueden pasarse como argumentos, devolverse, almacenarse en registros o listas, o pasarse a [funciones de GPU](#gpu-functions).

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

## Funciones de GPU

Una función de Ebi que recibe `ctx: ShaderContext` y devuelve un `Color` puede ejecutarse en la GPU por téxel mediante `ShaderTexture` o `Material.shader`. Usa la [aplicación parcial](#partial-application) para vincular uniformes y parámetros `sig` en vivo por nombre:

```ebi-demo-open
fn<sig> rings(ctx: ShaderContext, sig phase: Number, shadow: Color, tint: Color): Color {
    let x = ctx.aspect * (2 * ctx.u - 1) - 0.26 * cos(phase)
    let y = 2 * ctx.v - 1 - 0.26 * sin(phase)
    let distance = hypot(x, y)
    let wave = 0.5 + 0.5 * cos(20 * distance - 3 * phase)
    let glow = wave * wave / (1 + 1.15 * distance * distance)
    return Rgb(
        lerp(shadow.to_rgb().red, tint.to_rgb().red, glow),
        lerp(shadow.to_rgb().green, tint.to_rgb().green, glow),
        lerp(shadow.to_rgb().blue, tint.to_rgb().blue, glow),
    )
}

fn<sig> plasma(ctx: ShaderContext, sig phase: Number): Color {
    let x = ctx.aspect * (2 * ctx.u - 1)
    let y = 2 * ctx.v - 1
    let flow_x = x + 0.38 * sin(2 * y + 0.95 * cos(3 * x + phase))
    let flow_y = y + 0.33 * cos(2.4 * x - 0.95 * sin(3 * y - phase))
    let current = sin(3.8 * flow_x + 2.6 * flow_y + 1.4 * sin(2.7 * flow_y - phase))
    let shear = cos(1.7 * flow_x - 4.6 * flow_y + 1.2 * sin(2.1 * flow_x + phase))
    let seam = sin(4.5 * flow_y + 2.4 * flow_x + 1.6 * current)
    let glow = 0.5 + 0.24 * current + 0.18 * shear + 0.08 * seam
    let rim = 1 - abs(seam)
    let hue = TAU * (0.56 + 0.89 * glow - 0.21 * shear)
    let highlight = glow * glow * (0.6 * glow + 0.18 * rim * rim)
    let chroma = 0.5 * glow * (1 - highlight)
    return Rgb(
        highlight + chroma * (1 + cos(hue)),
        highlight + chroma * (1 + cos(hue - TAU / 3)),
        highlight + chroma * (1 + cos(hue + TAU / 3)),
    )
}

mut progress = 0
sig phase = TAU * progress
let ripple_shader = rings(phase = phase, shadow = Color("dark4"), tint = Color("blue1"))
let plasma_shader = plasma(phase = phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = plasma_shader)}/>
    </Box>
</Box>
animate(progress, to = 1, duration = 6s, ease = "linear")
```

### `ShaderContext` y subconjunto compatible

- `ctx.u`, `ctx.v` y `ctx.uv` proporcionan coordenadas normalizadas desde la esquina superior izquierda.
- `ctx.resolution` devuelve el tamaño de la textura en píxeles, `ctx.aspect` es el ancho dividido por el alto y `ctx.dpi` indica los PPP del visor.
- Los argumentos vinculados mantienen la comprobación de tipos; los parámetros `sig` vinculados se muestrean en cada fotograma y actualizan la textura de GPU automáticamente.
- Omite `size` en `ShaderTexture` para coincidir con las dimensiones en píxeles del fotograma de `Image`, o pasa `size` para una [textura](types/textures.md) de resolución fija.
- Tipos de entrada vinculados compatibles: `Number` sin unidades, `Bool`, `Color` y listas numéricas de tamaño fijo.
- Construcciones de cuerpo compatibles: aritmética, comparaciones, `let`, `if`, `return`, indexación de listas con constantes, `Rgb`, `Color` literal, lecturas de canales RGB, funciones matemáticas compatibles y llamadas directas a funciones auxiliares puras. La evaluación en GPU usa flotantes de 32 bits; devuelve canales de color finitos y normalizados.

### Matemáticas en CPU y GPU

El código normal de Ebi y los shaders de textura, material, vértices y fragmentos comparten operaciones escalares y vectoriales. Las operaciones escalares incluyen `fract`, `lerp`, `smoothstep`, `clamp` y trigonometría. Las operaciones vectoriales incluyen `dot`, `norm`, `normalize` y `cross`. Usa listas de longitud fija de dos a cuatro números para vectores de shader y de tres números para `cross`. Normalizar un vector cero devuelve cero.

Ambas funciones de ruido de gradiente toman un `List<Number, 2>` de dos elementos y devuelven `[value, dx, dy]`, donde `dx` y `dy` son las derivadas parciales analíticas respecto a las coordenadas de entrada. Úsalas en código normal de Ebi y en shaders de vértices y fragmentos de malla.

| Función | Retícula e interpolación |
| --- | --- |
| `perlin_noise([x, y])` | Ruido Perlin mejorado con interpolación quíntica en una retícula cuadrada. |
| `simplex_noise([x, y])` | Ruido de gradiente Simplex con atenuación radial en una retícula triangular. |

### Exportar WGSL

`shader_wgsl(shader = ripple_shader)` devuelve el código fuente de cómputo WGSL generado sin ejecutar una pasada de GPU. Un host WebGPU vincula una textura de almacenamiento RGBA8 en el grupo 0, enlace 0, y realiza el despacho en grupos de trabajo de 8×8. El enlace 1 es un búfer empaquetado de solo lectura de flotantes de 32 bits que comienza con los PPP seguidos de los argumentos vinculados en los desplazamientos indicados en el código fuente generado (`Bool` usa 0/1; `Color` usa canales sRGBA rectos).
