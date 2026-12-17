# Blender

Na komputerach stacjonarnych Shrimply używa lokalnej instalacji programu Blender
do inspekcji i renderowania plików `.blend` bezpośrednio na osi czasu. Źródła
programu Blender wymagają zatwierdzenia przed inspekcją lub renderowaniem;
zobacz [Zaufanie do źródeł](../integrations.md#source-trust).

## Konfiguracja

W systemie macOS Shrimply domyślnie sprawdza ścieżkę
`/Applications/Blender.app/Contents/MacOS/Blender`. Aby wskazać inną instalację
(lub skonfigurować program Blender w systemach Linux i Windows), otwórz
**Ustawienia → Integracje**, kliknij **Wybierz…** w sekcji Blender i wskaż plik
wykonywalny programu Blender. Wybrana wersja programu Blender musi obsługiwać
Twój plik `.blend` (w tym skompresowane pliki `.blend`).

## Używanie sceny na osi czasu

Przeciągnij plik `.blend` na ścieżkę wideo lub wybierz **Dodaj → Importuj
media…**. Zaznacz klip, aby wybrać jego scenę, warstwę widoku, kamerę i
ustawienia podglądu w Inspektorze.
