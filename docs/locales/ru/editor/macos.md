# macOS

## Требования

- **ОС:** macOS 15 или новее.
- **Оборудование:** Mac на базе Apple Silicon.
- **Менеджер пакетов:** [Homebrew](https://brew.sh).

## Установка через Homebrew

Установите cask-пакет Shrimply:

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Чтобы обновиться до последней сборки:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
```

## Особенности платформы

- Cask автоматически снимает атрибуты карантина macOS при установке и
  обновлении (Shrimply подписан локальной подписью ad-hoc).
- По умолчанию в macOS Shrimply использует стиль окон Liquid Glass; изменить
  стили можно в разделе **Настройки → Внешний вид**.
