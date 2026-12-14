# Windows

Windows в настоящее время поддерживается сообществом.

## Требования

* **ОС**: Windows 10 или новее (x86_64).
* **GPU**: совместимый GPU NVIDIA (от Turing до Blackwell; серия GTX 900+ также может
  работать) с актуальными драйверами NVIDIA.

## Установка

### WinGet

Выполните следующую команду в PowerShell с установленным [WinGet](https://aka.ms/getwinget).

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

При первом использовании подтвердите запрос прав администратора с той же учётной записью Windows.
[Скрипт установки](https://shrimply.pages.dev/install.ps1)
проверяет SHA-256 сертификата каталога перед тем, как добавить его в доверенные на этом компьютере
и зарегистрировать источник Shrimply. Затем WinGet устанавливает Shrimply Dev для
вашей учётной записи. Откройте новый терминал, чтобы запустить `shrimply`.

Чтобы обновить Shrimply Dev, выполните

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### Портативный ZIP-архив

Загрузите ZIP-архив для Windows со страницы [GitHub Releases](https://github.com/soirihiroka/shrimply/releases),
распакуйте его и запустите `shrimply.exe`.
