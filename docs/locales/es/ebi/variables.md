# Variables

```ebi-demo-open
mut level = 0.25
let track_width = 252pt
sig bar_width = track_width * level
sig diameter = 32pt + 88pt * level
sig angle = 180deg * level

<Box flex-col items-center gap-12 x_align={Align.Center} y_align={Align.Center}>
    <Box width={track_width} h-120>
        <Box absolute width={diameter} height={diameter} rounded-full bg-green3
            position={[-25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
        <Box absolute w-84 h-54 rounded-6 bg-orange2 rotation={angle}
            position={[25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
    </Box>
    <Text font_size={36pt} font_weight={650} fill="light1">{level:.0%}</Text>
    <Box width={track_width} h-8 rounded-full bg-dark3>
        <Box absolute width={bar_width} h-full rounded-full bg-blue3
            x_align={Align.Start} y_align={Align.Center} />
    </Box>
</Box>

animate(level, to=0.9, duration=1.4s, ease="smootherstep")
animate(level, to=0.25, duration=1.4s, ease="smootherstep")
```


## Vinculaciones y reactividad

Ebi tiene tres formas de vinculación:

- `let` captura una instantánea inmutable de un valor tal como es en ese momento.
- `mut` crea una entrada mutable que puedes reasignar o controlar con `animate(...)`.
- `sig` define una señal reactiva derivada de otras entradas que se actualiza
  automáticamente cada vez que esas entradas cambian.

Los nombres estándar están protegidos y ocultar una vinculación envolvente es un
error.

Los atributos de los elementos mantienen expresiones activas. Usa
`let saved = level` cuando necesites una instantánea en lugar de una dependencia
activa. Las expresiones de señal deben ser puras y dos animaciones no pueden
escribir en la misma entrada `mut` al mismo tiempo.

Para pasar y devolver señales activas en funciones, consulta
[Parámetros y retornos de señal](functions.md#signal-parameters-and-returns).
Para animación de señales con fotogramas clave, consulta
[Curvas](types/curves.md).

## Entradas reflejadas

`reflect(default, key=..., label=...)` expone una entrada tipada en tiempo de
ejecución en el ámbito del módulo para poder ajustar valores en el inspector de
Shrimply, en el entorno de pruebas del navegador o en la
[CLI](cli.md#reflected-input-overrides):

```ebi-demo
let title = reflect("Opening titles")
let accent = reflect(Color("blue3"), key="palette.accent", label="Accent Color")
let max_lines: Option<Number> = reflect(None)
let opacity: Percent<0%, 100%, 5%> = reflect(50%)
let style = { fill=reflect(Color("light1")), radius=reflect(12pt) }
{title=title, colors=[accent, style.fill], max_lines=max_lines, opacity=opacity, style=style}
```


### Tipos numéricos y de unidades acotados

`Percent<0%, 100%, 5%>` declara un mínimo inclusivo, un máximo inclusivo y un
paso de control del inspector en ese orden. Los tres argumentos usan la unidad
del tipo base; por ejemplo, `Number<0.25, 3, 0.05>` para la velocidad de
reproducción o `Duration<0s, 2s, 50ms>` para un retardo. Un valor explícito como
`53%` sigue siendo válido dentro de los límites, y Ebi comprueba los límites
tanto en los valores predeterminados como en las anulaciones.

Nombra cualquiera de los argumentos para establecerlos de forma independiente.
Por ejemplo, `Length<step=1pt>` mantiene la longitud sin límites y asigna a su
control del inspector un incremento de 1 pt. `Length<12pt, step=1pt>` también
establece un mínimo. Los límites e incrementos omitidos usan la configuración del
tipo base.

### Reglas de reflexión

- Las claves predeterminadas son `relative/file.ebi::variable_name` (además de
  rutas de campos anidados como `style.fill`). Establece un `key="..."` explícito
  para mantener estables las anulaciones guardadas al renombrar variables; las
  claves duplicadas fallan.
- `reflect` debe ejecutarse una sola vez en el ámbito del módulo, fuera de funciones auxiliares, bucles y ramas. En una declaración `sig` debe ser el inicializador completo; pon los cálculos en una señal separada.

### Compartir valores entre clips

En Shrimply, `let gain = reflect(100)` otorga al clip una constante editable. Usa `sig level = reflect(0.25)` cuando la entrada también deba aceptar una conexión. El valor predeterminado suministra el valor local hasta que lo sobrescribas o conectes una fuente.

Antepón `export` a un `let` o `sig` de nivel superior para ofrecer su valor a otros clips. Por ejemplo, esta escena exporta un número cambiante y un color editable.

```ebi
export let accent = reflect(Color("red"))
mut progress = 0
export sig wave = progress * 0.5
<Box w-100 h-100 fill={accent} opacity={wave}/>
animate(progress, to=1, duration=2s)
```

En el inspector **Signals** del clip receptor, selecciona una exportación compatible en el menú **source** de la entrada. El menú enumera las escenas y las [expresiones de propiedades](expressions.md) de la misma secuencia y excluye las conexiones que crearían un ciclo. Shrimply muestrea la fuente en el tiempo actual de la secuencia usando el propio reloj del clip de origen. Elige **Local** para desconectar y recuperar tu valor local. Una exportación ausente aparece como **Unavailable** hasta que desconectes o elijas un reemplazo.
