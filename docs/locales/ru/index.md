# Документация Shrimply

## Редактор

<span id="run-shrimply"></span><span id="create-a-project"></span><span id="open-a-project"></span>
- [Установка](editor/install.md): установите через Flatpak в [Linux](editor/linux.md), Homebrew в [macOS](editor/macos.md), WinGet в [Windows](editor/windows.md), Obtainium на [Android](editor/android.md) или попробуйте экспериментальную [веб-версию](editor/web.md) на [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) (не рекомендуется для реальной работы).
- [Рабочая область](editor/index.md): предпросмотр, Инспектор, Библиотека медиа, контекстные видеоскопы и мониторинг уровней звука.
- [Медиа](editor/media.md): поддерживаемые форматы, ремуксинг MKV/WebM, клипы Krita, Ebi и 3D, а также субтитры.
- <span id="build-a-timeline"></span>[Таймлайн](editor/timeline.md): дорожки, панель инструментов, режимы перетаскивания, привязка к ритму, запись и наборы горячих клавиш.
- [Переходы](editor/transitions.md): маркеры на верхнем крае клипа, места склеек, отвязанные склейки движения и предпросмотр источников A/B.
- [Модификаторы](editor/effects.md): векторные и растровые этапы, маскирование, запекание кэша, ключевые кадры и инструменты рисования.
- <span id="save-and-export"></span>[Экспорт](editor/export.md), [Обмен таймлайнами](editor/interchange.md), [Интеграции](editor/integrations.md) (включая [Локальный ИИ](editor/integrations/local-ai.md) и [Google AI](editor/integrations/google-ai.md)) и [CLI](editor/cli.md).

## Ebi

Ebi (Expression-based Interpreter) — это язык Shrimply для процедурной
анимационной графики и выражений свойств.

- [Быстрый старт](ebi/quickstart.md) и [Синтаксис](ebi/syntax.md): [Переменные](ebi/variables.md), [Функции](ebi/functions.md) и [Типы данных](ebi/types.md).
- [Компоновка](ebi/layout.md): flex-контейнеры, утилиты стилей, прокрутка, [Текст](ebi/layout/text.md), [Код](ebi/code.md) и [Математика](ebi/layout/tex.md).
- [Цвета и градиенты](ebi/graphics.md): перцептивное смешивание цветов, линейные градиенты, [Материалы и эффекты](ebi/graphics/materials-and-effects.md), [Текстуры](ebi/graphics/textures.md) и [Шейдеры](ebi/graphics/shaders.md).
- [Элементы](ebi/elements.md) и [Графики](ebi/charts.md): контуры, значки, изображения, видео, 2D- и 3D-камеры и диаграммы.
- [Анимация](ebi/animation.md), [Выражения свойств](ebi/expressions.md), [Ebi CLI](ebi/cli.md) и [Настройка редактора](ebi/editor-setup.md).

## Серверы

- [Серверы](servers/index.md): когда стоит запускать сервер совместной работы или сервер вычислений.
- [Сервер проектов](servers/project-server.md): совместные проекты, история ревизий, синхронизация медиа и ретрансляция захвата в реальном времени.
- [Сервер вычислений](servers/compute-server.md): распознавание речи, OCR, сегментация SAM 2, 3D-трекинг камеры и генерация видео.

## Проект

[Участие в разработке](contributing.md) · [Лицензии](licenses.md)
