# Modificadores

Los modificadores cambian el aspecto o el sonido de un clip. Selecciona un clip y abre **Efecto**
en el inspector para añadir un modificador y ajustar sus parámetros.

## Cómo se combinan los modificadores

Cada modificador actúa sobre el resultado del que está encima. Para crear un fondo
para un título, usa **Corrección de color** para resaltar los tonos cálidos de un atardecer,
**Recorte** para encuadrar el sol y **Desenfoque gaussiano** para suavizar los detalles detrás
del texto.

![El mismo atardecer en cada paso, desde la toma original hasta colores más cálidos, un recorte cuadrado y un desenfoque suave.](../img/editor-modifier-stages.svg)

Los modificadores disponibles dependen del clip y de los efectos ya aplicados. **Vectorizar** convierte una imagen en trazados para efectos vectoriales y [transiciones](transitions.md#visual-intros-and-outros). Puedes añadir **Desenfoque gaussiano**, **Invertir** y otros efectos de píxeles directamente a texto y formas. El origen sigue siendo editable. Coloca los efectos de trazado como **Trazado tembloroso** antes del primer efecto de píxeles. Mover **Transformación** antes o después de un desenfoque cambia si escalas el dibujo limpio o el resultado desenfocado.

Usa **Rasterizar** cuando quieras elegir la cuadrícula de muestreo. También funciona en imágenes y vídeo. Establece los dos valores de **Tamaño** de forma independiente. Por ejemplo, en un lienzo de 1920 × 1080, una cuadrícula de 320 × 270 con sobremuestreo **Más cercano** da a cada muestra un rectángulo de 6 × 4. Usa **Pixelar** para controles directos de tamaño de bloque.

**Relación de aspecto del píxel** muestra el ancho de una muestra dividido por su altura en este punto de la pila. Cambiarla edita la escala horizontal del siguiente **Transformación**, añadiendo un Transformar centrado si es necesario. Editar esa escala o la cuadrícula de muestreo actualiza la relación. No se guarda ningún valor de estiramiento por separado. Para una transformación sesgada, enmascarada o controlada por expresiones, edita la transformación directamente.

Para reutilizar un efecto, elige **Copiar** en su tarjeta y luego **Pegar modificadores** en el clip de destino. **Reemplazar propiedades** (<kbd>Ctrl+Shift+V</kbd> / <kbd>⌘⇧V</kbd>) reemplaza todas las propiedades y modificadores del clip de destino.

**Animar una marioneta Inochi2D desde vídeo**

1. Inicia un servidor de cómputo. La captura facial usa PyTorch en el dispositivo seleccionado y prefiere una GPU CUDA cuando está disponible. Para un servidor de desarrollo local, ejecuta `make dev-compute-server`. La primera configuración descarga y verifica los pesos. La imagen del servidor los incluye para uso sin conexión.
2. En el editor de escritorio, selecciona un vídeo y añade **Inochi2D** como su primer modificador habilitado. Elige **Servidor de captura** antes de seleccionar un modelo. El predeterminado se ejecuta en localhost. Un servidor remoto recibe fotogramas JPEG redimensionados del vídeo, incluido el fondo. Usa solo un servidor en el que confíes.
3. Elige un archivo `.inp` o `.inx` en **Modelo**. La marioneta reemplaza la imagen del vídeo. Deshabilita el modificador para volver a ver el original.

El rostro más prominente de cada fotograma controla los parámetros correspondientes de cabeza, ojos, cejas y boca. Nombres convencionales como `Head:: Yaw-Pitch`, `Eye:: Left:: Blink` y `Mouth:: Shape` funcionan automáticamente. Usa **Intensidad de expresión** para ajustar el movimiento y anima con fotogramas clave **Física** para liberar o reiniciar el movimiento secundario.

La marioneta tiene su propia transformación. La posición es un desplazamiento desde el centro del lienzo. El escalado vuelve a dibujar la malla a la resolución de salida. El detalle fino sigue dependiendo de las texturas del modelo.

La vista previa puede mostrar la pose de reposo o el último fotograma resuelto mientras se ejecutan la captura y la simulación. El editor guarda en caché el movimiento facial localmente para reutilizarlo entre marionetas. Reencuadrar la marioneta mantiene intactas la captura y la simulación. La exportación espera a la pose solicitada. Si la primera captura falla, comprueba el servidor y el modelo, y luego deshabilita y vuelve a habilitar el modificador para reintentar.

Con la [CLI](cli.md), pasa el modelo al añadir el modificador. Sustituye el proyecto, el ID del clip y la ruta del archivo por los tuyos. Elimina `--dry-run` para aplicarlo.

```sh
shrimply --project shot.shrimplydb clips add-modifier --item-id "$CLIP_ID" --modifier Inochi2D --index 0 --model /path/to/avatar.inx --dry-run
```

Para control directo sobre los parámetros individuales del rig y los controladores de física, consulta [Inochi2D en Ebi](../ebi/elements/media.md).

## Tarjetas de clip integradas

Encima de la pila de modificadores, los clips visuales ofrecen tarjetas fijas:

- Reproducción controla la velocidad (fracciones exactas; los valores negativos reproducen al revés),
  la limitación de velocidad de fotogramas (Nativa o una tasa personalizada aplicada tanto a los elementos visuales como a
  los fotogramas clave) y el modo de repetición (Repetir, Ping-pong, Mantener o Vacío).
- Estabilización ofrece estabilización de cámara L1 y MeshFlow (se desactiva cuando hay activo un
  flujo de vídeo con máscara alfa).
- Composición controla la visibilidad, el sobremuestreo, la opacidad, el modo de fusión y una
  máscara alfa a nivel de tarjeta.
- Transformación y Desenfoque de movimiento ajustan posición, escala, rotación, punto de anclaje,
  ángulo de obturación, fase y número de muestras.

Los clips de audio importados comienzan con un modificador de Ganancia a 0 dB a menos que un
[proyecto importado](interchange.md) especifique otro nivel. Puedes reordenarlo, desactivarlo
o eliminarlo como cualquier otro modificador.

### Atenuación automática de audio

Selecciona el clip y elige **Función** en **Reproducción** o, para generadores y teclados, en **Salida**. Asigna **Principal** a la voz y **Fondo** a la música. Al reproducir o exportar, el fondo baja 12 dB cuando se oye el audio principal. Se mantiene bajo durante pausas breves y recupera el volumen gradualmente en silencios más largos.

La música con artista y con portada o con álbum y número de pista se importa como fondo. Las grabaciones, los archivos etiquetados como voz y los que no tienen suficientes datos se importan como audio principal. Puedes cambiar la función en cualquier momento.

## Caché de renderizado

En lugar de un menú de proxies independiente, añade un modificador de Caché en el punto de una pila visual
o de audio que quieras prerrenderizar:

- En clips visuales rasterizados, añade Caché, elige un preajuste H.265 (Compacto, Equilibrado,
  Alto o Sin pérdida) y haz clic en **Precalcular** (o **Recalcular** tras cambios anteriores en la pila).
- En clips de audio, añade Caché, elige Opus (Compacto, Equilibrado, Alto) o FLAC
  sin pérdida y haz clic en **Precalcular** / **Recalcular**.

## Tres formas de enmascarar

| Enfoque | Cómo configurarlo | Uso típico |
| --- | --- | --- |
| Máscara de cabecera de tarjeta | Haz clic en el icono de Máscara en la cabecera de Composición (en salida rasterizada) o en cualquier tarjeta de modificador rasterizado que no sea Caché. | Restringir la opacidad o un solo efecto (como desenfoque o gradación de color) a un Rectángulo, Elipse o Polígono dibujado en el lienzo con controles de calado, redondez e inversión. |
| Modificador Máscara de clip a clip | Añade el modificador rasterizado Máscara y arrastra su botón **Origen** desde el inspector hasta otro clip visual en la línea de tiempo. | Usar texto animado, formas, vídeo o una escena de Ebi de otra pista como mate alfa o de luminancia en vivo. |
| Segment Anything 2 | Añade Segment Anything 2 (o Relleno transparente), coloca puntos de primer plano/fondo o un recuadro en el lienzo de vista previa y haz clic en **Analizar**. | Seguir y aislar sujetos en movimiento a lo largo de fotogramas de vídeo mediante un [Servidor de inferencia](../servers/compute-server.md). |

## Catálogo de modificadores

| Etapa o pista | Modificadores |
| --- | --- |
| Escena 3D (`.obj`) | Suelo, Luz puntual, Sol, Objeto 3D, Forma 3D, Texto 3D |
| Vectorial | Transformar, Opacidad, Repetir, Trazado tembloroso, Desplazamiento de trazado (solo Pintura), HSV, Máscara de texto (solo Texto) |
| Ráster: transformación y límites | Transformar, Recortar (porcentaje o píxeles), Esquinas, Límites de textura, Muestreo, Distorsión de lente, Temblor de cámara |
| Ráster: color y tono | Corrección de color, Etalonaje, Curvas de color, Transformación de espacio de color, LUT, Mezclador de canales, Duotono, Invertir, Posterizar, Umbral, Tramado |
| Ráster: desenfoque, resplandor y nitidez | Desenfoque gaussiano, Desenfoque direccional, Desenfoque radial, Desenfoque de zoom, Desenfoque bokeh, Tilt-shift, Enfocar, Resplandor, Viñeta |
| Ráster: iluminación | Destello de lente, Rayos anamórficos, Estrella, Halación, Rayos de luz, Fugas de luz, Barrido de luz |
| Ráster: tiempo y reducción de ruido | Eco, Desplazamiento temporal, Reducción de ruido de vídeo |
| Ráster: incrustación, mates y caché | Opacidad, Incrustación cromática, Incrustación de luminancia, Máscara, Segment Anything 2, Relleno transparente, Contorno alfa, Sombra paralela, Caché |
| Ráster: estilizar y deformar | Kuwahara, Mosaico, Puntos, Semitono, CRT, Ruido, Aberración cromática, Detección de bordes, Relieve, Erosionar, Ojo de pez, Remolino, Abultar, Onda, Espejo, Caleidoscopio, Mapa de desplazamiento, Desplazamiento turbulento, Glitch |
| Audio | Caché, Ganancia, Panorama, Tono, Reducción de ruido (RNNoise / DeepFilterNet), Ecualizador de 3 bandas, Filtro, Puerta de ruido, Amplitud estéreo, Trémolo, Bitcrusher, Chorus, Compresor, Limitador, Reverberación, Primer plano, Micrófono de teléfono, Eco, Distorsión, [Cambio de voz](integrations/local-ai.md#speech-and-voice) |

Para un zoom de velocidad con bordes de color, añade **Desenfoque de zoom** y sube **Separación de colores**. Mueve **Centro** al punto que debe permanecer nítido. Para añadir reflejos de una fuente de luz, coloca **Destello de lente** sobre ella. **Estelas anamórficas** y **Estrella** captan las zonas brillantes del clip. Sube **Umbral** para aislar las altas luces más brillantes.

En **Curvas de color**, elige un canal y arrastra los puntos verticalmente. RGB y los canales de color individuales tienen cinco niveles de entrada fijos. Las tres curvas de tono tienen seis puntos alrededor de la rueda de color. Cada canal conserva sus cambios cuando cambias a otro. Anima puntos individuales o usa **Mezcla** para atenuar toda la corrección.

Para controlar **Mapa de desplazamiento** con otro clip, arrastra **Origen** sobre ese clip en la línea de tiempo. El rojo controla el desplazamiento horizontal y el verde controla el desplazamiento vertical. Las zonas de gris medio y transparentes dejan la imagen en su sitio. **Fase** rota la dirección del desplazamiento. Borra el origen para volver al mapa procedural.

Tres modificadores usan fotogramas anteriores del mismo clip, incluidos los efectos situados por encima de ellos en la pila. Al principio de un clip solo usan los fotogramas disponibles.

- **Eco** mezcla copias anteriores del clip. Establece **Intervalo entre fotogramas** para la distancia entre copias y **Decaimiento** para la rapidez con la que se desvanece la estela.
- **Desplazamiento temporal** recorre fotogramas anteriores a lo largo de la imagen. **Ángulo** controla la dirección y **Fotogramas** limita el retardo.
- **Reducción de ruido de vídeo** alinea hasta cuatro fotogramas anteriores y suaviza píxeles cercanos dentro de cada fotograma. Baja **Umbral** para conservar más detalle. Pon **Intensidad temporal** en cero para aplicar solo filtrado espacial. El motor de renderizado de escritorio usa flujo óptico. El navegador busca movimiento dentro de un píxel.

Cada fotograma adicional necesita memoria. Si una pila supera el presupuesto del motor de renderizado, reduce **Fotogramas** o **Copias**, o precalcula los efectos anteriores con **Caché**.

## Fotogramas clave, curvas y expresiones

Las propiedades animables del inspector tienen botones de Fotogramas clave y Expresión:

- El gráfico de fotogramas clave edita valores escalares en modo RawValue, velocidad espacial o de color
  en modo Speed y opciones discretas en modo Step, con 73 preajustes de aceleración
  (Manim Smooth por defecto) y copiar y pegar fotogramas clave con <kbd>Ctrl+C</kbd> / <kbd>Ctrl+V</kbd>
  (<kbd>⌘C</kbd> / <kbd>⌘V</kbd>).
- El botón de código junto a una propiedad evalúa una [expresión de Ebi](../ebi/expressions.md)
  a partir del `value` actual de la propiedad (como `value + sin(t * 4) * 20`) y
  puede enrutar señales entre clips en Señales.

## Clips y herramientas de Pintura

Al seleccionar un clip de Pintura (creado desde **Añadir → Añadir clip… → Pintura**) se añaden herramientas de dibujo
vectorial a la barra izquierda del panel de Vista previa:

| Herramienta | Atajo | Acción |
| --- | --- | --- |
| Pluma | <kbd>B</kbd> | Dibuja trazos vectoriales (<kbd>[</kbd> / <kbd>]</kbd> cambia el tamaño del pincel; las muestras eligen una textura de pincel). |
| Relleno | <kbd>F</kbd> | Rellena áreas cerradas. |
| Borrador | <kbd>E</kbd> | Borra segmentos de trazos. |
| Ajustar puntos | Mantén <kbd>Ctrl</kbd> | Remodela los puntos de control de los trazos existentes. |
| Transformación de trazos | <kbd>T</kbd> | Mueve, escala o rota los trazos seleccionados. |
| Papel cebolla | −1 / +1 | Superpone fotogramas de Pintura adyacentes para animación fotograma a fotograma. |
