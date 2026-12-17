# Transiciones

Las entradas y salidas animan el inicio o el final de un solo clip (incluso sobre pistas
inferiores o transparencia). Las transiciones de corte conectan dos clips contiguos en la misma
pista.

![Arrastra una esquina superior hacia dentro para crear una entrada o salida. Haz clic en la parte superior del corte para añadir una transición entre clips.](../img/editor-transitions.svg)

## Controladores y gestos en la línea de tiempo

Mueve el puntero a lo largo del borde superior de un clip. Aparece una cruz en las
esquinas y donde dos clips se encuentran.

1. Arrastra hacia dentro desde la esquina superior izquierda para una entrada o desde la esquina superior derecha
   para una salida. Arrastra el controlador para ajustar la duración.
2. Para añadir una transición de corte, haz clic en la parte superior del corte donde se unen dos clips.
   Elimina primero cualquier entrada o salida que haya en ese corte. En un corte vacío, arrastra hacia la izquierda para
   una salida o hacia la derecha para una entrada.
3. Arrastra cualquiera de los dos controladores exteriores para redimensionar la transición de forma uniforme a ambos lados
   del corte. Arrastra el borde superior entre los controladores para mover el corte.
4. Haz clic en el área sombreada debajo de los controladores para inspeccionar la transición.
   Abre **Origen** en el inspector para reproducir una vista previa A/B aislada (mostrando tarjetas A
   y B, reproducción de trazos, transformación de texto o medidores de audio A/B).
5. Para eliminar una transición, arrastra su controlador de vuelta al borde del clip o al corte
   hasta que la duración llegue a cero. No pulses <kbd>Delete</kbd>,
   <kbd>Backspace</kbd> ni <kbd>D</kbd> mientras haya una transición seleccionada, ya que
   los atajos de eliminación borran el propio clip.

## Cortes de movimiento vinculados y desvinculados

Seis transiciones visuales de corte (Barrido rápido, Zoom brusco, Giro, Empuje con rebote, Volteo y
Glitch) son preajustes de movimiento que muestran un interruptor **Vinculado** en el inspector:

- Cuando Vinculado está activado (opción predeterminada), los clips saliente y entrante comparten
  el mismo movimiento y las mismas curvas.
- Desactiva Vinculado para dar a los clips saliente y entrante diferentes preajustes
  y curvas de movimiento (por ejemplo, sacar el clip saliente girando mientras
  el clip entrante entra rebotando).
- Mientras Vinculado está desactivado, los menús Saliente y Entrante solo muestran esos seis
  preajustes de movimiento. Vuelve a activar Vinculado para regresar a mezclas estándar como
  Fundido cruzado o Barrido.

## Entradas y salidas visuales

Las entradas y salidas están disponibles en todos los clips visuales excepto en los elementos 3D (`OBJ` y
Gaussian Splatting), de subtítulos y de comentarios. Cada extremo de un clip conserva su
propia configuración.

| Clips | Tipos disponibles | Notas |
| --- | --- | --- |
| Todos los clips visuales | Fundido, Deslizar, Deslizar + Fundido, Latigazo, Caída, Ascenso, Pop, Zoom + Desenfoque, Encender TV / Apagar TV, Volteo, Glitch, Barrido, Iris, Barrido de reloj, Zoom, Giro, Desenfoque, Pixelar, Disolver, Pliegue triangular, Origami, Barrido de estelas, Cuadrícula | Pop y Caída añaden resorte o rebote; Latigazo añade desenfoque direccional; Zoom + Desenfoque elige un punto de enfoque; Cuadrícula revela con círculos, cuadrados, rombos o hexágonos (pon Intensidad de dirección en 0% para animar todas las celdas a la vez). |
| Clips de texto | Morfing | Anima letra por letra o palabra por palabra. |
| Clips de pintura | Dibujo | Reproduce los trazos con opciones de superposición de trazos, temporización por longitud y revelado del relleno. |
| Clips vectoriales (Texto, Forma, Pintura, SVG, Imagen vectorizada) | Escribir / Borrar escritura, Crear, Ensamblaje de facetas, Coalescer, Corriente de contorno, Refracción suave, Resolución morfológica, Relleno vivo, Difusión inversa / Difusión | Elige orden Secuencial o Simultáneo entre trazados. |

## Transiciones de corte y fundidos de audio

| Categoría | Tipos |
| --- | --- |
| Visual: estándar | Fundido cruzado, Fundido a través de color, Barrido, Morfing, Iris, Barrido de reloj, Disolver, Deslizar, Empuje, Zoom |
| Visual: preajustes de movimiento | Barrido rápido (dirección, desenfoque de movimiento), Zoom brusco (intensidad), Giro (rotación), Empuje con rebote (dirección), Volteo (perspectiva), Glitch (intensidad) |
| Audio: entrada y salida | Fundido con curva de interpolación seleccionable |
| Audio: transición de corte | Potencia constante o Lineal |
