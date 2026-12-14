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

Altere a interpolação do primeiro quadro-chave para `"hold"`. O ponto permanece em sua primeira posição até o próximo quadro-chave. `"linear"` move-se em uma taxa constante, enquanto `"bezier"` suaviza o movimento através dos quadros-chave.

## Valores com quadros-chave

Uma `Curve<T>` mapeia o tempo para um escalar numérico ou uma List numérica de tamanho fixo.

```ebi-signature
curve.sample(time: Duration): T
curve.at(progress: Number): T
curve.duration(): Duration
```

`sample` usa um carimbo de tempo exato; `at` usa progresso normalizado 0..1.
Valores fora do intervalo dos quadros-chave mantêm a extremidade mais próxima.
Tempos negativos falham.

`animate` aceita `to=` com uma duração ou `curve=`. Com uma curva,
a duração padrão é seu último carimbo de tempo; uma duração explícita a reajusta no tempo.
`ease` não pode ser combinado com `curve`.

## Argumentos de quadro-chave

`Keyframe(time: Duration, value: T, ...)` retorna um registro usado em
`Curve(keys=[...])`. Todos os quadros-chave devem ter unidades e comprimentos de List correspondentes.

| Argumento | Tipo / padrão | Significado |
| --- | --- | --- |
| `time` | `Duration`; obrigatório | Carimbo de tempo; o primeiro quadro-chave é zero, e os tempos seguintes aumentam estritamente. |
| `value` | Escalar numérico ou List numérica de tamanho fixo; obrigatório | Valor no quadro-chave. |
| `interpolation` | `"bezier"` (padrão), `"linear"`, `"hold"` | Como este quadro-chave se conecta ao próximo. |
| `tangents` | `"auto_clamped"` (padrão), `"auto"`, `"manual"` | Alças automáticas com/sem limitação de ultrapassagem, ou alças manuais. |
| `handle_in` / `handle_out` | `{time: Duration, value: T}` opcional | Deslocamentos a partir deste quadro-chave; o tempo de entrada é não positivo e o de saída é não negativo. |

Reflita a List de quadros-chave para editá-la no Shrimply. Curvas permitem de 2 a 4096
quadros-chave, até 256 canais e 65.536 componentes de quadro-chave/canal; a duração finita
é de no máximo duas horas. As alças devem permanecer ordenadas dentro de cada segmento.

## Caminhos geométricos

`Curve(points=[[0,0], [10,20], [30,20]])` define um caminho sem um relógio.
`at(progress)` amostra a distância ao longo dele; `direction(progress)` retorna sua
tangente. Anime um valor escalar de progresso para controlar a velocidade de deslocamento.
`sample` com tempo, `duration` e `animate(curve=...)` exigem quadros-chave.

Passe um caminho 2D como alvo de `move_to`. Seus primeiro e último pontos definem as
posições inicial e final do elemento. Use duas coordenadas `pt` ou duas porcentagens
em cada ponto, com as mesmas unidades em todo o caminho.

```ebi
let arc = Curve(points=[[-120pt, 80pt], [0pt, -75pt], [120pt, 80pt]])
marker.move_to(arc, duration=800ms)
```

Caminhos geométricos usam temporização linear por padrão e aceitam `ease=`. Caminhos
com quadros-chave usam seus carimbos de tempo e alças de suavização. Defina `duration=`
para reajustá-los no tempo.
