# Presenter

La vista previa web de Ebi abre automáticamente las animaciones de duración finita con pausas `page()` como presentaciones. Usa las flechas para cambiar de página y el icono de las cuatro esquinas para activar o desactivar la pantalla completa.

* La reproducción comienza al abrir y se detiene en la primera parada `page()`.
* <kbd>Flecha derecha</kbd>, <kbd>Av Pág</kbd> o <kbd>Espacio</kbd> avanza a la siguiente parada.
* <kbd>Flecha izquierda</kbd> o <kbd>Re Pág</kbd> retrocede a la parada anterior (o vuelve a la última parada alcanzada durante una transición).
* <kbd>F11</kbd> alterna la pantalla completa; <kbd>Escape</kbd> sale de la pantalla completa.

Coloca `page()` en la secuencia de animación exterior donde deba pausarse la reproducción. El presentador también se detiene al final de cualquier animación después del último `page()`. El renderizado normal de Ebi trata `page()` como de duración cero. Usa `wait(duration)` para pausas temporizadas. Las capas persisten entre páginas, así que oculta o anima la salida de los elementos anteriores al avanzar.

```ebi-scene
scenes/presenter.ebi
```

Desde la CLI, renderiza una sola parada con `ebi render deck.ebi --page 1 --output slide.png`, o exporta todas las páginas de una sola pasada con `ebi pages deck.ebi --output slides/`.
