# macOS

## Requisitos

- **SO:** macOS 15 o posterior.
- **Hardware:** Mac con Apple Silicon o Intel.

## Instalar en un Mac con Intel

Descarga el archivo `macos-x86_64.zip` de [Versiones](https://github.com/soirihiroka/shrimply/releases), descomprímelo y mueve la app a Aplicaciones.

## Instalar con Homebrew (Apple Silicon)

Instala el cask de Shrimply:

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Para actualizar a la última compilación:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
```

## Notas de la plataforma

- El cask elimina automáticamente los atributos de cuarentena de macOS al
  instalar y actualizar (Shrimply cuenta con firma ad-hoc).
- Shrimply utiliza el estilo de ventana Liquid Glass de forma predeterminada en
  macOS; cambia los estilos en **Configuración → Apariencia**.
