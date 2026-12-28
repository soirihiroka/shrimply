# Servidor de lenguaje

Las integraciones de VS Code, Zed y Neovim buscan la
[CLI de Shrimply](../../editor/cli.md) en `PATH`, `~/.local/bin/shrimply` y
las ubicaciones estándar de aplicaciones de macOS antes de recurrir al ejecutable independiente `ebi-lsp` en
`PATH`.

## Valores de proyecto en vivo al pasar el cursor

Cuando usas `shrimply ebi lsp`, al pasar el cursor sobre una entrada `reflect(...)` en un archivo
`.ebi` guardado se muestra el valor resuelto para cada clip coincidente en las sesiones activas
de proyectos de Shrimply. Los proyectos en directorios superiores se descubren
automáticamente, o puedes pasar `--project /path/to/project.shrimplydb` de forma explícita.
Guarda el búfer para ver los valores en vivo.

## Otros editores LSP

Cualquier editor con un cliente LSP estándar por stdio puede ejecutar `shrimply ebi lsp` (o
un ejecutable independiente `ebi-lsp` compilado con `make -C editor/crates/ebi lsp-build`).
