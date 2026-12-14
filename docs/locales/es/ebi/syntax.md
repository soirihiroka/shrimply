# Sintaxis

## Sentencias, bloques y comentarios

* Los bloques usan llaves `{ ... }`. La sangría es estética.
* Termina una sentencia con punto y coma o con un salto de línea donde el siguiente
  token no pueda continuarla. Una nueva línea que empiece por `(` o `[` continúa
  una llamada o una expresión de indexación; usa punto y coma para iniciar allí
  una sentencia separada.
* Mantén el valor de retorno en la misma línea que `return`, o abre un paréntesis
  en esa línea para un valor multilínea. Un `return` sin valor produce `Unit`.
* Los comentarios comienzan con `#` fuera de cadenas y se extienden hasta el
  final de la línea (los colores hexadecimales deben ir entre comillas:
  `Color("#3584e4")`). Las líneas consecutivas con `#` o `##` encima de una
  función se convierten en la
  [documentación de la función](functions.md#function-documentation).
* Los argumentos con nombre y los valores de registros usan `=`
  (`wait(duration=1s)`, `{ field = value }`). Los dos puntos declaran tipos
  (`name: Type`) y separan entradas de diccionario (`{"key": value}`).
* En las firmas, `?` marca un argumento opcional (`name?: String`).
* `"home" / "user"` une segmentos de ruta según las reglas de rutas de la
  plataforma anfitriona (`"home/user"` en Unix, `home\user` en Windows).

## Condicionales

Usa `if ready { ... }` o `if (ready) { ... }`, y encadena ramas con `else if`.
Usa `ready ? 1 : 0` para elegir un valor; solo se ejecuta la rama seleccionada.
Los condicionales anidados como `a ? 1 : b ? 2 : 3` se agrupan como
`a ? 1 : (b ? 2 : 3)`.

## Sentencias match

Usa `match` para ramificar según un valor de cadena o enumeración. Cada `case`
tiene un bloque y solo se ejecuta el bloque que coincide. Las variantes de
enumeración enlazan su contenido con `case Variant(binding) { ... }`. Usa un
`case _` final para cualquier valor restante; para un `String` sin restricciones,
se requiere un caso de respaldo.

```ebi-demo
fn priority(status: String): Number {
    match status {
        case "urgent" { return 0 }
        case "normal" { return 1 }
        case _ { return 2 }
    }
}
priority("urgent")
```

## Bucles y módulos

* `for item in collection { ... }` y `repeat count { ... }` ejecutan bucles de
  preparación acotados. No se permite la recursión.
* `import` resuelve los módulos de forma relativa al módulo actual y comprueba
  la presencia de ciclos. Los módulos importados nunca reproducen animaciones
  automáticamente.

## Sintaxis de etiquetas XML

Una etiqueta XML llama a cualquier función —ya sean [elementos](elements.md)
integrados o [funciones](functions.md) definidas por el usuario— con argumentos
con nombre. La función puede devolver cualquier tipo.

```ebi-demo
fn badge(numeric: Number, mode: "short" | "long", label: String, active: Bool): String {
    return "{label} {numeric} {mode} {active}"
}

<badge numeric-1 mode-short label="Take" active />
```

* Escribir `active` sin valor proporciona `true`; omitir un argumento `Bool`
  proporciona `false`. Usa `active={expression}` para un valor calculado.
* Un argumento numérico puede usar `numeric-1`, `numeric--1` para valores
  negativos, o una unidad como `width-24pt`.
* Una opción de unión de literales de cadena puede usar `mode-short`. Para un
  `String` sin restricciones, escribe `label="Take"`.
* Las utilidades de estilo se asignan a los mismos nombres de parámetro; por
  ejemplo, `w-24` proporciona un argumento `width` en puntos.

El contenido anidado entre etiquetas se pasa como la lista `children`. El texto
sin formato dentro de una lista de elementos se convierte en un elemento `Text`;
envuelve una expresión de cadena entre llaves (`{"hello"}`) para pasar un valor
`String` en su lugar. Las funciones genéricas infieren los argumentos de tipo a
partir de los argumentos y los hijos, o aceptan argumentos de tipo explícitos en
la etiqueta:

```ebi-demo
fn collect<T>(children: List<T>): List<T> { return children }
fn identity<T>(value: T): T { return value }

<collect>
    <identity<Number> value-3 />
    {4}
</collect>
```

Una función hija en línea puede devolver un elemento fijo con propiedades
animadas. Pasa esos valores como parámetros `sig` y úsalos en las propiedades
del hijo.
