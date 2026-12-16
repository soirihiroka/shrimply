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

Cambia el nivel objetivo para ver cómo el círculo hace zoom, el rectángulo gira y
el indicador de progreso se actualiza al mismo tiempo.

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

Cambia el título, el color de acento o la opacidad arriba para ver cómo se
actualiza el registro. **Restablecer** restaura los valores predeterminados.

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
- `reflect` se ejecuta una sola vez en el nivel del módulo. En una declaración `sig` debe ocupar todo el inicializador. Usa otra señal para los cálculos.

### Compartir valores entre clips

Con `let`, `reflect` crea una constante editable. Con `sig` también permite conectar una fuente. Añade `export` a una declaración de nivel superior para compartir el valor.

```ebi
export let accent = reflect(Color("red"))
mut progress = 0
export sig wave = progress * 0.5
<Box w-100 h-100 fill={accent} opacity={wave}/>
animate(progress, to=1, duration=2s)
```

En **Signals**, elige una fuente compatible de la misma secuencia. La lista excluye las conexiones que generarían ciclos. **Local** recupera el valor local.
