# Curvas

```ebi-demo-open
let route = Curve(keys=[
    Keyframe(time=0s, value=-138pt, interpolation="linear"),
    Keyframe(time=1s, value=0pt),
    Keyframe(time=2s, value=138pt),
    Keyframe(time=3s, value=-138pt)
])
mut position_x = -138pt
let track = <Box w-300 h-4 rounded-full bg-dark3 x_align={Align.Center} y_align={Align.Center}/>
let marker = <Box w-34 h-34 rounded-full fill="green3" position={[position_x,0pt]} x_align={Align.Center} y_align={Align.Center}/>
track
marker
animate(position_x, curve=route)
```

Cambia la interpolación de la primera clave a `"hold"`. El punto permanece en su primera posición hasta la siguiente clave. `"linear"` se mueve a un ritmo constante, mientras que `"bezier"` suaviza el movimiento a través de las claves.

## Valores con fotogramas clave

Una `Curve<T>` asigna el tiempo a un escalar numérico o a una List numérica de tamaño fijo.

```ebi-signature
curve.sample(time: Duration): T
curve.at(progress: Number): T
curve.duration(): Duration
```

`sample` usa una marca de tiempo exacta; `at` usa un progreso normalizado de 0..1.
Los valores fuera del intervalo de claves mantienen el extremo más cercano. Los tiempos negativos fallan.

`animate` toma `to=` con una duración o `curve=`. Con una curva,
la duración toma por defecto su última marca de tiempo; una duración explícita cambia su temporización.
`ease` no se puede combinar con `curve`.

## Argumentos de fotograma clave

`Keyframe(time: Duration, value: T, ...)` devuelve un registro utilizado en
`Curve(keys=[...])`. Todas las claves deben tener unidades y longitudes de List coincidentes.

| Argumento | Tipo / valor predeterminado | Significado |
| --- | --- | --- |
| `time` | `Duration`; obligatorio | Marca de tiempo; la primera clave es cero y los tiempos siguientes aumentan estrictamente. |
| `value` | Escalar numérico o List numérica de tamaño fijo; obligatorio | Valor en la clave. |
| `interpolation` | `"bezier"` (predeterminado), `"linear"`, `"hold"` | Cómo se conecta esta clave con la siguiente. |
| `tangents` | `"auto_clamped"` (predeterminado), `"auto"`, `"manual"` | Manejadores automáticos con o sin limitación de sobreimpulso, o manejadores manuales. |
| `handle_in` / `handle_out` | `{time: Duration, value: T}` opcional | Desplazamientos respecto a esta clave; el tiempo de entrada no es positivo y el de salida no es negativo. |

Refleja la List de claves para editarla en Shrimply. Las curvas permiten entre 2 y 4096 claves, hasta
256 canales y 65 536 componentes clave/canal; la duración finita es de como máximo dos
horas. Los manejadores deben permanecer ordenados dentro de cada segmento.

## Trazados geométricos

`Curve(points=[[0,0], [10,20], [30,20]])` define un trazado sin reloj.
`at(progress)` muestrea la distancia a lo largo de él; `direction(progress)` devuelve su
tangente. Anima un valor escalar de progreso para controlar la velocidad de desplazamiento. `sample`
temporizado, `duration` y `animate(curve=...)` requieren fotogramas clave.

Pasa un trazado 2D como destino de `move_to`. Su primer y último punto establecen las
posiciones inicial y final del elemento. Usa dos coordenadas `pt` o dos porcentajes
en cada punto, con las mismas unidades en todo el trazado.

```ebi
let arc = Curve(points=[[-120pt, 80pt], [0pt, -75pt], [120pt, 80pt]])
marker.move_to(arc, duration=800ms)
```

Los trazados geométricos usan temporización lineal de forma predeterminada y aceptan `ease=`. Los trazados con
fotogramas clave usan sus marcas de tiempo y manejadores de suavizado. Establece `duration=` para cambiar su temporización.
