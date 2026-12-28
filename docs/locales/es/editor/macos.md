# macOS

## Requisitos

- **SO:** macOS 15 o posterior.
- **Hardware:** Mac con Apple Silicon o Intel compatible con Metal y VideoToolbox.

## Instalar en un Mac con Intel

Descarga el archivo `macos-x86_64.zip` correspondiente a tu canal desde [Lanzamientos](https://github.com/soirihiroka/shrimply/releases), descomprímelo y mueve la aplicación a Aplicaciones. Estas compilaciones usan firma ad-hoc. Las descargas opcionales de RED y Blackmagic RAW solo están disponibles para Apple Silicon en macOS.

## Instalar con Homebrew (Apple Silicon)

Instala Shrimply Tumbleweed (compilaciones continuas desde `main`):

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Para instalar Shrimply Dev (compilaciones de desarrollo activo desde `dev`) junto con Tumbleweed como `Shrimply Dev.app`:

```console
$ brew install --cask soirihiroka/tap/shrimply-dev
```

Para actualizar a las últimas compilaciones:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
$ brew upgrade --cask soirihiroka/tap/shrimply-dev
```

## Notas de la plataforma

- Ambos casks eliminan automáticamente los atributos de cuarentena de macOS al instalar y actualizar (Shrimply tiene firma ad-hoc).
- Shrimply usa de forma predeterminada el estilo de ventana Liquid Glass en macOS; cambia los estilos en **Configuración → Apariencia**.
