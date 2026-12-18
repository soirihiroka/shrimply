# macOS

## Требования

- **ОС:** macOS 15 или новее.
- **Оборудование:** Mac на базе Apple Silicon или Intel.

## Установка на Mac с процессором Intel

Скачайте архив `macos-x86_64.zip` со [страницы релизов](https://github.com/soirihiroka/shrimply/releases), распакуйте его и перенесите приложение в папку «Программы».

## Установка через Homebrew (Apple Silicon)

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
