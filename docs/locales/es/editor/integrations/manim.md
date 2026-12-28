# Manim

Shrimply puede colocar una escena de [3b1b Manim](https://github.com/3b1b/manim) en la
línea de tiempo. La escena se renderiza con el tamaño de lienzo y la frecuencia de fotogramas del proyecto, con un
fondo transparente.

Los archivos de Manim necesitan aprobación antes de ejecutarse. Consulta [Confianza de fuentes](../integrations.md#source-trust).

Las escenas de Manim solo funcionan en proyectos locales de escritorio y no son compatibles con proyectos compartidos de [Project Server](../../servers/project-server.md) ni con el [editor web](../web.md). Como Manim ejecuta Python directamente sobre archivos locales y puede importar módulos hermanos o recursos externos, renderiza las escenas de Manim a archivos multimedia antes de añadirlas a un proyecto compartido.

## Crear una escena

Shrimply utiliza una versión fijada de ManimGL. En Windows y Flatpak, la primera
vez que abres una escena de Manim, Shrimply descarga el entorno de Manim y
lo almacena en caché para usarlo sin conexión. Windows utiliza `uv` desde la variable de entorno `UV`
o tu `PATH` cuando está disponible. De lo contrario, Shrimply descarga y verifica
`uv.exe` y lo guarda en `%LOCALAPPDATA%\Shrimply\uv`.

Los archivos de escena importan `manimlib` y definen al menos una subclase de `Scene`.

```python
from manimlib import *


class HelloShrimply(Scene):
    def construct(self):
        square = Square()
        circle = Circle()
        circle.set_fill(BLUE, opacity=0.5)

        self.play(ShowCreation(square))
        self.wait()
        self.play(ReplacementTransform(square, circle))
        self.wait()
```

Las llamadas `play` y `wait` de la escena determinan su duración. Shrimply actualiza
el elemento de la línea de tiempo a esa duración después de cargar la escena. Una escena sin ninguna
llamada a `play` o `wait` se convierte en un único fotograma fijo.

## Importar y editar una escena

Importa el archivo `.py` en una pista de vídeo con **Importar contenido multimedia…**, o arrástralo
a la línea de tiempo. Selecciona el elemento para abrir sus controles de Manim en el inspector.

Si el archivo define varias clases de escena, elige una con el control **Escena**.
Cambiar la escena borra los valores de los parámetros de la escena seleccionada
anteriormente. **Suavizado** suaviza los bordes y tarda más tiempo.

Después de editar el código fuente de Python, haz clic en el botón de recarga del inspector de Manim
para reconstruir la escena y actualizar su lista de escenas y parámetros. Los errores de Python
aparecen en el mismo inspector.

## Exponer parámetros en el inspector

`shrimply_manim` convierte los valores de Python en controles del inspector. Cada llamada
devuelve el valor establecido en Shrimply, o el valor predeterminado si aún no se ha establecido.
Shrimply proporciona `shrimply_manim` mientras carga la escena. No forma parte
del Manim oficial.

Llama a las funciones dentro de `construct` para que cada escena exponga únicamente sus propios
controles:

```python
from fractions import Fraction

from manimlib import *
from shrimply_manim import use_color, use_fraction, use_float, use_option


class ReflectedScene(Scene):
    def construct(self):
        radius = use_float(
            1.0,
            min=0.25,
            max=3.0,
            step=0.25,
            key="radius",
            label="Radius",
        )
        color = use_color("blue3", key="color", label="Color")
        entrance = use_option(
            ["Draw", "Fade"],
            key="entrance",
            label="Entrance",
        )
        hold = use_fraction(
            Fraction(1, 2),
            key="hold",
            label="Hold time",
        )

        circle = Circle(radius=radius)
        circle.set_fill(color, opacity=0.5)
        if entrance == "Draw":
            self.play(ShowCreation(circle))
        else:
            self.play(FadeIn(circle))
        self.wait(hold)
```

### Controles disponibles

| Función | Control del inspector | Opciones útiles |
| --- | --- | --- |
| `use_int(default=0)` | Campo de número entero | `min`, `max` y `step` positivo |
| `use_float(default=0.0)` | Campo decimal | `min`, `max` y `step` positivo |
| `use_fraction(default=Fraction(0))` | Campo decimal exacto | Úsalo para duraciones y otros valores que deban permanecer exactos |
| `use_color(default="blue3")` | Selector de color | Un valor `#RRGGBB` o un color de Adwaita desde `blue1` hasta `blue5`, y del mismo modo para green, yellow, orange, red, purple, brown, light y dark |
| `use_option(options, default=None)` | Menú de selección | Una secuencia no vacía de cadenas únicas; la primera es la predeterminada cuando se omite `default` |
| `use_bool(default=False)` | Interruptor | `True` o `False` |
| `use_string(default="")` | Campo de texto de una sola línea | Cualquier cadena de texto |

Todas las funciones aceptan también los argumentos solo por nombre `key` y `label`.
`label` es el nombre que se muestra en el inspector. `key` es el identificador estable
utilizado para guardar el valor en el proyecto.

### Directrices para parámetros

* Asigna a cada parámetro una clave `key` explícita y única. Una clave generada sigue
  el orden de llamada, por lo que añadir o mover un parámetro puede asociar un valor guardado al
  control equivocado.
* Mantén las llamadas de forma incondicional y en un orden estable, para que el inspector permanezca
  fijo cuando cambie otro parámetro.
* Trata el tipo de una clave `key` como inmutable. Si cambia el tipo, elige una clave nueva o restablece
  el parámetro en el inspector.
* Un parámetro en el ámbito del módulo, incluido uno en un módulo hermano que importe la
  escena, aparece en todas las escenas del archivo. Los valores específicos de cada escena pertenecen
  a `construct`.
