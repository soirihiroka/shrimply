# Windows

Сборки для Windows поддерживаются сообществом.

## Требования

- **ОС:** Windows 10 или новее (x86-64).
- **GPU:** GPU NVIDIA (от Turing до Blackwell; серия GTX 900+ также может работать) с актуальными драйверами NVIDIA.
- **Менеджер пакетов:** [WinGet](https://aka.ms/getwinget) (входит в состав Установщика приложений Windows).

## Установка через WinGet

Выполните скрипт настройки в PowerShell, чтобы зарегистрировать источник WinGet
для Shrimply и установить Shrimply Dev:

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Подтвердите запрос прав администратора при первой установке с той же учётной
записью Windows, затем откройте новый терминал для использования `shrimply`.

Чтобы обновиться до последней сборки:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
```

### Портативный архив

В качестве альтернативы загрузите `.zip`-архив для Windows со страницы
[GitHub Releases](https://github.com/soirihiroka/shrimply/releases), распакуйте
его и запустите `shrimply.exe`.
