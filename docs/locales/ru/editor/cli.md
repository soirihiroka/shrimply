# CLI

На настольных системах выберите **Установить** в разделе **Настройки → Интеграции → Командная строка**, чтобы добавить `shrimply` и `ebi` в `PATH` (после этого перезапустите терминал). Ссылка `ebi` запускает [Ebi CLI](../ebi/cli.md) через тот же исполняемый файл.

## Поиск команды

```console
$ shrimply --help
$ shrimply cli search "trim a clip"
$ shrimply clips trim --help
$ shrimply schema clips trim
```

Используйте `--project PATH`, чтобы выбрать проект, и `--dry-run`, чтобы предварительно просмотреть поддерживаемые правки.

## Проекты и активные сессии

```console
$ shrimply project list --server http://localhost:27486 --query "Demo"
$ shrimply project sessions list
```

Обе команды возвращают `target`, который можно передать в `--project` или задать через `SHRIMPLY_PROJECT` (локальный путь к `.shrimp` или `SERVER_URL#PROJECT_UUID`). Задайте в `SHRIMPLY_CLIP` UUID клипа из `clips list`, чтобы не указывать целевой клип повторно. Явно переданные флаги переопределяют значения из переменных окружения.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

## Рендеринг проекта

Выполните рендеринг проекта `.shrimp`, не открывая редактор (если есть активная сессия, рендеринг использует её текущий снимок):

```console
$ shrimply render --project project.shrimp -o video.mp4
$ shrimply render --help
```

Сначала импортируйте [внешние таймлайны](interchange.md) и сохраните их как `.shrimp` в редакторе. Источники Blender и Manim должны быть предварительно одобрены в разделе **Настройки → Доверенные источники**.

## Тестирование производительности воспроизведения

- `shrimply player performance --project project.shrimp` считывает скользящие средние значения времени и перцентили P95/P99 (в наносекундах) из открытой сессии редактора.
- `shrimply player benchmark --project project.shrimp --frames 120` запускает холодный и тёплый проходы без графического интерфейса в нативном воркере предпросмотра и выводит отчёт о пропускной способности, задержках и профилировании по этапам.
