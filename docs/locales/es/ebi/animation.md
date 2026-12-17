# Animación

Ebi distribuye las animaciones en el tiempo de la misma forma en que un [Box](layout.md) distribuye los elementos en el espacio. Una `Animation` planifica sus hijos. Sus atributos `gap`, `padding` y `margin` aceptan duraciones como `250ms`, mientras que las formas siguen utilizando puntos o porcentajes para sus posiciones.

```ebi-demo-open
fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} font_weight={650} fill="light1" position={[x, 37%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let rise = [0%, -44%]
let fall = [0%, 44%]

fn bob(item: Element, leg: Duration): Animation {
    return <Animation flow="sequence">
        {item.shift(rise, duration=leg, ease="smootherstep")}
        {item.shift(fall, duration=leg, ease="smootherstep")}
    </Animation>
}

fn square(x: Percent, color: Color): Element {
    return <Box w-32 h-32 rounded-6 fill={color} position={[x, 16%]}
        x_align={Align.Center} y_align={Align.Center} />
}

let blue = square(-33%, Color("blue3"))
let violet = square(-11%, Color("purple3"))
let orange = square(11%, Color("orange2"))
let green = square(33%, Color("green3"))

<Animation>
    {caption(-33%, "Parallel")}
    {caption(-11%, "Sequence")}
    {caption(11%, "Offset")}
    {caption(33%, "Repeat")}
    {blue}{violet}{orange}{green}
</Animation>

<Animation duration={3s}>
    <Animation flow="parallel">
        {bob(blue, 950ms)}
        {blue.rotate_to(180deg, duration=1.9s, ease="linear")}
    </Animation>
    <Animation flow="sequence" padding={150ms} gap={180ms}>
        {violet.shift(rise, duration=650ms, ease="smootherstep")}
        <Animation margin_start={150ms}>
            {violet.rotate_to(180deg, duration=650ms, ease="linear")}
        </Animation>
        {violet.shift(fall, duration=650ms, ease="smootherstep")}
    </Animation>
    <Animation position_mode="absolute" offset={750ms}>
        {bob(orange, 650ms)}
    </Animation>
    {bob(green, 350ms).repeat(4)}
</Animation>
```


## Flujo y espaciado

| Control | Efecto en la línea de tiempo |
| --- | --- |
| `flow="parallel"` | Los hijos se ejecutan simultáneamente de forma predeterminada. Cada uno tiene su propia duración. Un grupo con tamaño automático adopta la duración más larga dentro del flujo más su propio relleno. |
| `flow="sequence"` | Los hijos se reproducen en orden. Las sentencias de animación de nivel superior también se reproducen en orden. |
| `gap` | Inserta tiempo entre hijos adyacentes en una secuencia. |
| `stagger={150ms}` | En flujo paralelo, añade 150ms al retraso inicial de cada hijo sucesivo. Los hijos absolutos conservan su propia temporización y no cuentan para el retraso. |
| `padding`, `padding_start`, `padding_end` | Reservan tiempo al principio y al final de un grupo. `padding` define ambos extremos, y los atributos específicos de cada extremo pueden sobrescribirlo. |
| `margin`, `margin_start`, `margin_end` | Reservan tiempo alrededor de un hijo dentro del flujo de su padre. `margin` define ambos extremos. |
| `wait(500ms)` | Añade una pausa explícita como hijo o como sentencia de nivel superior. |
| `wait_until("reveal", at=2s)` | Mantiene la escena actual hasta los dos segundos desde el inicio de la fuente Ebi. |


### Sincronizar con la narración

Usa `wait_until` directamente en el script de entrada, una vez por cada nombre literal único. Una marca debe situarse en o después del final de la animación anterior. La siguiente acción comienza en la marca, por lo que editar una pausa anterior deja las marcas posteriores en sus tiempos especificados.

```ebi-scene
scenes/cues.ebi
```

En Shrimply, arrastra un nombre por la parte inferior del clip de Ebi para cambiar su tiempo en ese clip. El marcador se ajusta a un fotograma del proyecto y permanece dentro de las pausas disponibles. Suelta para guardar una edición o deshaz para restaurar su tiempo anterior. Los tiradores de recorte del clip tienen prioridad en los bordes. Las etiquetas aparecen en la pasada original en el nivel superior. También puedes editar el tiempo en el inspector, incluso cuando las etiquetas están demasiado juntas para mostrarse. La CLI acepta una anulación de duración como `--set cue.reveal='"3/2s"'`.

## Alinear acciones en una duración fija

Define el atributo `duration` de un grupo para asignarle una ventana de tiempo. Usa `justify` para distribuir el tiempo sobrante dentro de esa ventana, después de descontar el relleno, los espacios (`gap`) y los márgenes. Cada cuadrado siguiente tiene la misma subida, bajada y ventana de tres segundos.

```ebi-demo-open
type Alignment = "start" | "center" | "end" | "between" | "around" | "evenly"

fn compare(x: Percent, mode: Alignment): Animation {
    let tile = <Box w-22 h-22 rounded-5 bg-blue3 position={[x, 20%]}
        x_align={Align.Center} y_align={Align.Center} />
    return <Animation>
        <Text font_size={10pt} fill="light1" position={[x, 39%]}
            x_align={Align.Center} y_align={Align.Center}>{mode}</Text>
        {tile}
        <Animation flow="sequence" duration={3s} justify={mode}>
            {tile.shift([0%, -50%], duration=550ms, ease="smootherstep")}
            {tile.shift([0%, 50%], duration=550ms, ease="smootherstep")}
        </Animation>
    </Animation>
}

<Animation>
    {compare(-40%, "start")}
    {compare(-24%, "center")}
    {compare(-8%, "end")}
    {compare(8%, "between")}
    {compare(24%, "around")}
    {compare(40%, "evenly")}
</Animation>
```

- `start`, `center` y `end` colocan la secuencia como un bloque. En flujo paralelo, `center` y `end` alinean cada hijo individualmente respecto a la ventana.
- `between` coloca todo el tiempo sobrante entre los movimientos, por lo que ese cuadrado pasa más tiempo en la parte superior.
- `around` asigna a los extremos exteriores la mitad de tiempo sobrante que al espacio entre los movimientos. `evenly` asigna la misma proporción a cada espacio.

## Dimensionar, desplazar y recortar un grupo

| Control | Efecto en la línea de tiempo |
| --- | --- |
| `duration="auto"` | El valor predeterminado. Mide los hijos del grupo que están dentro del flujo. |
| `duration="match_parent"` | Usa la duración de contenido del padre restringido después de aplicar el relleno y los márgenes del hijo. Asigna al padre una duración fija o una duración resuelta a partir de su propio padre. |
| `offset` | Adelanta o retrasa un hijo respecto a su inicio programado. Un hijo relativo conserva su espacio original en la secuencia. |
| `position_mode="absolute"` | Sitúa un hijo a partir del inicio del contenido del padre, más su desplazamiento (`offset`) y su margen inicial. No ocupa tiempo en el flujo del padre. |
| `overflow="hidden"` | El valor predeterminado. Recorta las acciones hijas a la ventana del grupo. Un movimiento recortado mantiene el valor que alcanzó en el límite. |
| `overflow="visible"` | Permite que los hijos sigan ejecutándose más allá de la ventana del grupo, dentro de los límites de tiempo que los contengan. |


```ebi-demo-open
fn marker(x: Percent, color: Color): Element {
    return <Box w-30 h-30 rounded-6 fill={color} position={[x, 18%]}
        x_align={Align.Center} y_align={Align.Center} />
}

fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} fill="light1" position={[x, 39%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let blue = marker(-33%, Color("blue3"))
let purple = marker(-11%, Color("purple3"))
let orange = marker(11%, Color("orange2"))
let green = marker(33%, Color("green3"))
let rise = [0%, -46%]
let fall = [0%, 46%]

fn round_trip(item: Element, clipping: "hidden" | "visible"): Animation {
    return <Animation flow="sequence" duration={1.5s} overflow={clipping}>
        {item.shift(rise, duration=1s, ease="linear")}
        {item.shift(fall, duration=1s, ease="linear")}
    </Animation>
}

<Animation>
    {caption(-33%, "Fill time")}
    {caption(-11%, "Start early")}
    {caption(11%, "Clip")}
    {caption(33%, "Overflow")}
    {blue}{purple}{orange}{green}
</Animation>

<Animation duration={3s} padding={250ms}>
    <Animation duration="match_parent" target={blue}>
        <MoveTo to={Curve(points=[[-33%, 18%], [-33%, -28%], [-33%, 18%]])}
            duration="match_parent" ease="linear" />
    </Animation>
    <Animation flow="sequence" padding_start={250ms} gap={150ms}>
        <Animation offset={-250ms}>
            {purple.shift(rise, duration=750ms, ease="linear")}
        </Animation>
        {purple.shift(fall, duration=750ms, ease="linear")}
    </Animation>
    {round_trip(orange, "hidden")}
    {round_trip(green, "visible")}
</Animation>
```

## Reutilizar y repetir un plan

Asigna una `Animation` a una variable o devuélvela desde una función y colócala donde quieras que se reproduzca. La función `bob` de la demostración devuelve una secuencia. `bob(green, 350ms).repeat(4)` la reproduce cuatro veces en paralelo con los demás objetos. Usa `.repeat(forever)` para un ciclo positivo y finito que sigue ejecutándose. Una ventana contenedora fija puede recortar un bucle indefinido. Usa `wait(forever)` para mantener el fotograma actual indefinidamente.

## Métodos de animación

Llama a estos métodos sobre un elemento o una lista de elementos. Una acción muestra su objetivo cuando comienza. Para mostrar un elemento visual antes, coloca su nombre o XML directamente en el script o como hijo de una `Animation`. Configura `duration` y `ease` según sea necesario. La duración predeterminada es `300ms`. El movimiento usa `"spring"` de forma predeterminada, mientras que el desvanecimiento, el relleno y la revelación usan `"smootherstep"` de forma predeterminada.

| Método | Efecto |
| --- | --- |
| `move_to([x, y])`, `shift([dx, dy])` | Establecen una posición o añaden un desplazamiento. Usa longitudes o porcentajes. |
| `rotate_to(angle)`, `scale_to(number)` | Rotan o escalan. Un `Box` rota alrededor del centro de su rectángulo de disposición resuelto. |
| `transform_to(to)` | Transforma una forma en una forma de destino conservando la identidad del receptor. |
| `transform_from_copy(from)` | Anima el receptor a partir de una copia del origen, dejando el origen en su lugar. |
| `fill_to(color)` | Cambia el relleno. |
| `fade_in()`, `fade_out()` | Animan la opacidad. |
| `create()`, `uncreate()` | Dibujan o borran un contorno vectorial. |
| `write()`, `unwrite()` | Trazan y rellenan o borran un contorno. |
| `grow_from_center()`, `shrink_to_center()` | Escalan un elemento de tamaño fijo, centrado y sin rotación. |
| `expand_x(origin=50%)`, `stretch_x_to(number, origin=50%)` | Revelan o escalan horizontalmente desde un origen. |
| `ripple(origin=[0.5, 0.5], tint=..., grain=1)` | Reproduce una onda de presión transitoria a través de un `Box` (`[0, 0]` arriba a la izquierda a `[1, 1]` abajo a la derecha; duración predeterminada `825ms`). |

Usa `animate(input, to=value, duration=1s)` para modificar una [variable mutable](variables.md). Pasa `curve=` para animar a través de [fotogramas clave](types/curves.md).

### Etiquetas XML de animación

Cada método de animación de elemento tiene también una etiqueta equivalente en mayúscula inicial (como `<MoveTo>`, `<Shift>`, `<RotateTo>`, `<ScaleTo>`, `<FadeIn>`, `<FadeOut>`, `<FillTo>`, `<Create>`, `<Write>`, `<TransformTo>` y `<Ripple>`) que hereda `target={element}` de un grupo contenedor `<Animation target={...}>` (como en el ejemplo `duration="match_parent"` anterior).

### Transformar formas

```ebi-scene
scenes/transform.ebi
```


Pasa listas del mismo tamaño para transformar varias formas juntas. El emparejamiento sigue el orden de la lista. Con `match_shapes=true`, las geometrías locales idénticas se emparejan primero, ignorando posición, rotación, escala y color. Las formas restantes se emparejan por orden.

Usa elementos `Path` estáticos o elementos `Box` vacíos con longitudes fijas y rellenos sólidos. Empareja trazos abiertos con trazos abiertos, trazos cerrados con trazos cerrados y formas rellenas con formas rellenas. Usa las mismas coordenadas del padre, alineación, estilo de trazo, borde, efectos, estiramiento y revelado para cada par. Para un trazado centrado, establece ambas alineaciones del Box en `Align.Center`. Deja el relleno interno, el recorte y los materiales en un Box contenedor. La transformación controla conjuntamente forma, posición, rotación, escala, relleno y opacidad.

## Comprobaciones visuales

Usa `assert(inside_canvas(card), at=1s)` para detectar un elemento fuera de pantalla. Otras relaciones incluyen `above`, `below`, `left_of`, `right_of`, `contains`, `overlaps`, `disjoint` y `touches`. Por ejemplo, `always(one.above(two))` comprueba toda la animación.
