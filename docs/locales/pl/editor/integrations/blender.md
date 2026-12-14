# Blender

Na komputerach stacjonarnych Shrimply używa lokalnie zainstalowanej kopii programu Blender do odczytywania i renderowania plików `.blend`. W systemie macOS domyślnym plikiem wykonywalnym jest `/Applications/Blender.app/Contents/MacOS/Blender`. Aby użyć innej instalacji lub skonfigurować program Blender na innych platformach, otwórz menu aplikacji i wybierz Ustawienia → Integracje. W sekcji **Blender** kliknij **Wybierz…** i wskaż plik wykonywalny programu Blender. Shrimply sprawdzi wybrany plik wykonywalny i zapamięta go dla przyszłych projektów.

Blender odczytuje metadane pliku bezpośrednio, w tym ze skompresowanych plików `.blend`. Skonfigurowana instalacja programu Blender musi obsługiwać wersję danego pliku. Import zgłosi błąd, jeśli Blender nie będzie mógł otworzyć pliku.

Po wskazaniu programu Blender zaimportuj plik `.blend` na ścieżkę wideo za pomocą opcji Dodaj → Importuj media… lub przeciągnij go na oś czasu. Zaznacz element, aby wybrać jego scenę, warstwę widoku, kamerę i ustawienia podglądu w inspektorze.

Źródła programu Blender wymagają zatwierdzenia przed sprawdzeniem metadanych lub renderowaniem. Zobacz [Zaufanie do źródeł](../integrations.md#source-trust), aby poznać ustawienia zaufania dla plików i folderów.
