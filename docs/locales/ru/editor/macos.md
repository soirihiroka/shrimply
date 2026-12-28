# macOS

## Требования

- **ОС:** macOS 15 или новее.
- **Оборудование:** Mac с Apple Silicon или Intel с поддержкой Metal и VideoToolbox.

## Установка на Mac с процессором Intel

Скачайте архив `macos-x86_64.zip` для нужного канала из раздела [Releases](https://github.com/soirihiroka/shrimply/releases), распакуйте его и переместите приложение в папку «Программы». Эти сборки используют ad-hoc-подпись. Дополнительные модули для RED и Blackmagic RAW доступны на macOS только для Apple Silicon.

## Установка через Homebrew (Apple Silicon)

Установите Shrimply Tumbleweed (непрерывно обновляемые сборки из ветки `main`):

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Чтобы установить Shrimply Dev (актуальные сборки разработки из ветки `dev`) параллельно с Tumbleweed как `Shrimply Dev.app`:

```console
$ brew install --cask soirihiroka/tap/shrimply-dev
```

Чтобы обновиться до последних сборок:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
$ brew upgrade --cask soirihiroka/tap/shrimply-dev
```

## Особенности платформы

- Оба cask-пакета автоматически снимают атрибуты карантина macOS при установке и обновлении (Shrimply использует ad-hoc-подпись).
- На macOS Shrimply по умолчанию использует стиль окон Liquid Glass; изменить стиль можно в разделе **Настройки → Внешний вид**.
