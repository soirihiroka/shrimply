# Modificadores

Los modificadores cambian el aspecto o el sonido de un clip. Selecciona un clip y abre **Efecto**
en el inspector para añadir un modificador y ajustar sus parámetros.

## Cómo se combinan los modificadores

Cada modificador actúa sobre el resultado del que está encima. Para crear un fondo
para un título, usa **Corrección de color** para resaltar los tonos cálidos de un atardecer,
**Recortar** para encuadrar el sol y **Desenfoque gaussiano** para suavizar los detalles detrás
del texto.

![El mismo atardecer en cada paso, desde la toma original hasta colores más cálidos, un recorte cuadrado y un desenfoque suave.](../img/editor-modifier-stages.svg)

Los modificadores disponibles dependen del clip y de los efectos ya aplicados.
**Vectorizar** convierte una imagen en trazados para efectos vectoriales y
[transiciones](transitions.md#visual-intros-and-outros). **Rasterizar** convierte
contenido como formas o escenas 3D en píxeles para efectos como el desenfoque.

Para reutilizar un efecto, elige **Copiar** en su tarjeta y luego **Pegar modificadores** en
el clip de destino. **Reemplazar propiedades** (<kbd>Ctrl+Shift+V</kbd> / <kbd>⌘⇧V</kbd>)
reemplaza todas las propiedades y modificadores del clip de destino.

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

## Caché de renderizado

En lugar de un menú de proxies independiente, añade un modificador de Caché en el punto de una pila visual
o de audio que quieras prerrenderizar:

- En clips visuales rasterizados, añade Caché, elige un preajuste H.265 (Compacto, Equilibrado,
  Alto o Sin pérdida) y haz clic en **Hornear** (o **Volver a hornear** tras cambios anteriores en la pila).
- En clips de audio, añade Caché, elige Opus (Compacto, Equilibrado, Alto) o FLAC
  sin pérdida y haz clic en **Hornear** / **Volver a hornear**.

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
| Vector | Transformación, Opacidad, Repetir, Trazado tembloroso, Desplazamiento de trazado (solo Pintura), HSV, Máscara de texto (solo Texto) |
| Rasterizado: transformación y límites | Transformación, Recortar (porcentaje o píxeles), Fijar esquinas, Límites de textura, Muestreo, Distorsión de lente |
| Rasterizado: color y tono | Corrección de color, Gradación de color, Mezclador de canales, Duotono, Invertir, Posterizar, Umbral, Tramado |
| Rasterizado: desenfoque, brillo y enfoque | Desenfoque gaussiano, Desenfoque direccional, Desenfoque radial, Desenfoque de zoom, Enfocar, Resplandor, Viñeta |
| Rasterizado: incrustación, mates y caché | Opacidad, Clave de croma, Clave de luminancia, Máscara, Segment Anything 2, Relleno transparente, Contorno alfa, Sombra paralela, Caché |
| Rasterizado: estilizar y deformar | Kuwahara, Mosaico, Semitono, CRT, Ruido, Aberración cromática, Detección de bordes, Relieve, Erosionar, Ojo de pez, Remolino, Abultamiento, Onda, Espejo, Caleidoscopio, Mapa de desplazamiento |
| Audio | Caché, Ganancia, Panorama, Tono, Reducción de ruido (RNNoise / DeepFilterNet), EQ de 3 bandas, Filtro, Puerta de ruido, Amplitud estéreo, Trémolo, Bitcrusher, Coro, Compresor, Limitador, Reverberación, Primer plano, Micrófono de teléfono, Eco, Distorsión, [Cambio de voz](integrations/local-ai.md#speech-and-voice) |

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
