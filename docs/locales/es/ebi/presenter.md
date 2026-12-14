# Ebi Presenter

Abre una presentación 2D finita directamente con `ebi-presenter deck.ebi`.

* La reproducción comienza al abrir y se detiene en la primera parada `page()`.
* <kbd>Flecha derecha</kbd>, <kbd>Av Pág</kbd> o <kbd>Espacio</kbd> avanza a la siguiente parada.
* <kbd>Flecha izquierda</kbd> o <kbd>Re Pág</kbd> retrocede a la parada anterior (o vuelve a la última parada alcanzada durante una transición).
* <kbd>F11</kbd> alterna la pantalla completa; <kbd>Escape</kbd> sale de la pantalla completa.

Coloca `page()` en la secuencia de animación exterior donde deba pausarse la reproducción. El presentador también se detiene al final de cualquier animación después del último `page()`. El renderizado normal de Ebi trata `page()` como de duración cero. Usa `wait(duration)` para pausas temporizadas. Las capas persisten entre páginas, así que oculta o anima la salida de los elementos anteriores al avanzar.

```ebi
let first = <Text font_size={64pt}>First page</Text>
first
page()
first.shift([-120%, 0%], duration=0s)
let second = <Text font_size={64pt}>Second page</Text>
second
page()
second.shift([-120%, 0%], duration=300ms)
let third = <Text font_size={64pt}>Third page</Text>
third
page()
```

## Archivos de lanzamiento

Las etiquetas que comienzan con `ebi-presenter-v` publican archivos de lanzamiento en GitHub Releases:

* **Linux (x86_64)** está dirigido a Ubuntu 26.04 con Vulkan y Wayland o X11.
* **macOS (Apple Silicon)**: incluye bibliotecas nativas en `lib/`; mantén ese directorio junto al ejecutable.
