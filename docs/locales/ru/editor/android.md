# Android

## Требования

- **ОС:** Android 13 или новее.
- **Оборудование:** 64-битное устройство ARM (`arm64-v8a`) с поддержкой Vulkan 1.1 и аппаратным уровнем функций Android Vulkan 1.
- **Менеджер пакетов:** [Obtainium](https://obtainium.imranr.dev) (отслеживает GitHub Releases для автоматических обновлений).

## Установка через Obtainium

1. Установите [Obtainium](https://obtainium.imranr.dev) на ваше устройство.
2. Откройте [Добавить Shrimply Tumbleweed в Obtainium](https://apps.obtainium.imranr.dev/redirect?r=obtainium://app/%7B%22id%22%3A%22dev.shrimply.app%22%2C%22url%22%3A%22https%3A%2F%2Fgithub.com%2Fsoirihiroka%2Fshrimply%22%2C%22author%22%3A%22soirihiroka%22%2C%22name%22%3A%22Shrimply%22%2C%22additionalSettings%22%3A%22%7B%5C%22includePrereleases%5C%22%3Afalse%2C%5C%22fallbackToOlderReleases%5C%22%3Atrue%2C%5C%22includeZips%5C%22%3Atrue%2C%5C%22apkFilterRegEx%5C%22%3A%5C%22shrimply-android-arm64%5C%22%2C%5C%22versionDetection%5C%22%3Afalse%2C%5C%22sortMethodChoice%5C%22%3A%5C%22date%5C%22%7D%22%7D) и нажмите **Добавить**, чтобы установить непрерывно обновляемые сборки из ветки `main`.
3. При желании откройте [Добавить Shrimply Dev в Obtainium](https://apps.obtainium.imranr.dev/redirect?r=obtainium://app/%7B%22id%22%3A%22dev.shrimply.app.dev%22%2C%22url%22%3A%22https%3A%2F%2Fgithub.com%2Fsoirihiroka%2Fshrimply%22%2C%22author%22%3A%22soirihiroka%22%2C%22name%22%3A%22Shrimply%20Dev%22%2C%22additionalSettings%22%3A%22%7B%5C%22includePrereleases%5C%22%3Atrue%2C%5C%22fallbackToOlderReleases%5C%22%3Atrue%2C%5C%22includeZips%5C%22%3Atrue%2C%5C%22apkFilterRegEx%5C%22%3A%5C%22shrimply-dev-android-arm64%5C%22%2C%5C%22versionDetection%5C%22%3Afalse%2C%5C%22sortMethodChoice%5C%22%3A%5C%22date%5C%22%7D%22%7D), чтобы установить актуальные сборки разработки из ветки `dev` параллельно (`dev.shrimply.app.dev`).

### Установка APK вручную

В качестве альтернативы скачайте `shrimply-android-arm64.zip` (Tumbleweed) или `shrimply-dev-android-arm64.zip` (Dev) из раздела [GitHub Releases](https://github.com/soirihiroka/shrimply/releases), извлеките находящийся внутри `.apk` и установите его напрямую.

## Файлы и хранилище

Открывайте медиафайлы через системный диалог выбора документов, чтобы
импортировать копию. Сохранённые проекты и экспортированные рендеры отображаются
в приложении **Файлы** на Android.
