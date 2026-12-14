# Участие в разработке

Перед отправкой изменений ознакомьтесь с [условиями внесения вклада](https://github.com/soirihiroka/shrimply/blob/main/CONTRIBUTING.md).

## Документация

В документации используется версия Bun, зафиксированная в `docs/package.json`. Для работы песочницы Ebi установите Rust через rustup и установите Clang. При необходимости сборка устанавливает целевую платформу Rust WebAssembly и загружает зафиксированную версию wasm-bindgen CLI в Linux и macOS.

Из корневого каталога репозитория извлеките значки, используемые в документации.

```console
$ git submodule update --init external/adwaita-icon-theme external/icon-development-kit
```

В каталоге `docs/` выполните `bun install --frozen-lockfile` и `bun run dev` для предпросмотра в реальном времени. Из корневого каталога репозитория команда `make docs-check` проверяет ссылки и якоря и собирает `docs/build/`.

Для Cloudflare Pages используйте корневой каталог репозитория, команду сборки `make docs` и выходной каталог `docs/build`.
