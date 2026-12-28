# Google AI

Conecta una clave de API de Google AI para ejecutar clips de Generación de vídeo
y Generación de audio en la nube sin alojar un
[servidor de cómputo](../../servers/compute-server.md) local. Para voz,
segmentación, seguimiento de cámara 3D, OCR y generación local autohospedados,
consulta [IA local](local-ai.md).

## Configurar una clave de API

Abre **Ajustes → Integraciones → Google AI** y pega una clave de API de Google
AI, o define la variable de entorno `GEMINI_API_KEY` antes de iniciar Shrimply.
Una vez configurada una clave, Shrimply consulta automáticamente los modelos
disponibles de generación de vídeo y audio de Google AI.

## Generación de vídeo y audio

En una pista de vídeo o audio, elige **Añadir → Añadir clip… → Generación de
vídeo** o **Generación de audio**. Elige un modelo de Google AI en la pestaña
Efecto del Inspector, introduce tu instrucción y los clips multimedia de
referencia que necesites, y haz clic en **Generar** (**Volver a generar** sustituye el
clip generado).
