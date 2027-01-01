# Windows

Сборки для Windows поддерживаются сообществом.

## Требования

- **ОС:** Windows 10 или новее (x86-64).
- **GPU:** GPU NVIDIA (от Turing до Blackwell; серия GTX 900+ также может работать) с актуальными драйверами NVIDIA.
- **Менеджер пакетов:** [WinGet](https://aka.ms/getwinget) (входит в состав Установщика приложений Windows).

## Установка через WinGet

Запустите скрипт установки в PowerShell, чтобы зарегистрировать источник Shrimply для WinGet и установить Shrimply Tumbleweed (непрерывно обновляемые сборки из ветки `main`):

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Чтобы установить Shrimply Dev (актуальные сборки разработки из ветки `dev`) параллельно с Tumbleweed (добавляет команду `shrimply-dev`):

```powershell
irm https://shrimply.pages.dev/install-dev.ps1 | iex
```

Подтвердите запрос прав администратора при первой установке под той же учётной записью Windows, затем откройте новый терминал, чтобы использовать `shrimply` (или `shrimply-dev`).

Чтобы обновиться до последних сборок:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### Портативный архив

В качестве альтернативы скачайте `.zip`-архив для Windows (`shrimply-windows-x86_64.zip` для Tumbleweed или `shrimply-dev-windows-x86_64.zip` для Dev) из раздела [GitHub Releases](https://github.com/soirihiroka/shrimply/releases), распакуйте его и запустите `shrimply.exe` для Tumbleweed или `shrimply-dev.exe` для Dev.
