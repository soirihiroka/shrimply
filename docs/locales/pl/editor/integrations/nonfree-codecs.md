# Niewolne kodeki

Kompilacje desktopowe dla systemów Linux, macOS i Windows mogą dekodować
lokalny materiał RED R3D (`.r3d`) oraz Blackmagic RAW (`.braw`) poprzez
odizolowany proces roboczy, bez dołączania własnościowych pakietów SDK
producentów do głównego pliku binarnego edytora.

## Konfiguracja według formatu

| Format | Dostępność | Konfiguracja |
| --- | --- | --- |
| RED R3D (`.r3d`) | Linux x86-64 Flatpak, aplikacja macOS Apple Silicon, kompilacja Windows x86-64 | Otwórz **Ustawienia → Integracje → Niewolne kodeki**, zapoznaj się z umową licencyjną producenta, pobierz adapter i biblioteki uruchomieniowe, a następnie włącz dekodowanie dla nowych klipów. |
| Blackmagic RAW (`.braw`) i własne kompilacje | Kompilacja ze źródeł | Zbuduj proces roboczy oraz adaptery producentów względem pakietów SDK producentów, a następnie wskaż zmienną `SHRIMPLY_BRAW_WORKER` lub `SHRIMPLY_RED_WORKER` na plik wykonywalny procesu roboczego. Zobacz [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec), aby poznać wersje SDK i flagi kompilacji. |

Warunki licencyjne pakietów SDK i bibliotek uruchomieniowych producentów
znajdziesz w sekcji [Licencje](../../licenses.md#nonfree-sdk-and-codec-terms).
