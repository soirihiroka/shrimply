# Niewolne kodeki

Kompilacje dla systemów Linux, macOS i Windows mogą otwierać lokalne klipy RED R3D
(`.r3d`) oraz Blackmagic RAW (`.braw`) poprzez odizolowany proces roboczy kodeka
i pasujący adapter producenta. Edytor zachowuje swoją standardową ścieżkę FFmpeg
i buduje się bez pakietów SDK producentów.

## RED R3D i Blackmagic RAW

| Format | Dostępność | Konfiguracja |
| --- | --- | --- |
| RED R3D (`.r3d`) | Linux x86-64 Flatpak, aplikacja macOS Apple Silicon, Windows x86-64 ZIP | Zawiera plik binarny procesu roboczego. Otwórz **Ustawienia → Integracje → Niewolne kodeki**, aby zapoznać się z umową użytkownika końcowego oraz pobrać adapter i biblioteki uruchomieniowe, a następnie włącz lub wyłącz dekodowanie dla nowych klipów. |
| Blackmagic RAW (`.braw`) i własne kompilacje | Kompilacja ze źródeł | Zbuduj proces roboczy oraz adaptery producentów przy użyciu ich pakietów SDK, a następnie wskaż zmienną `SHRIMPLY_BRAW_WORKER` lub `SHRIMPLY_RED_WORKER` na plik wykonywalny procesu roboczego. Zobacz [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec), aby poznać flagi kompilacji, wersje SDK i szczegóły pakietowania. |

## Przesyłanie klatek

Każdy otwarty klip RAW działa we własnym procesie roboczym. Zdekodowane klatki
RGB48 na CPU są przesyłane przez pamięć współdzieloną przy użyciu wypożyczonych
próbek iceoryx2 bez dodatkowych kopii. W systemie Linux z opcjonalnym adapterem CUDA
i zgodnym rendererem NVIDIA klipy RED mogą być dekompresowane i poddawane
demozaikowaniu bezpośrednio na GPU za pomocą CUDA IPC i przesyłane do Vulkan.

Warunki licencyjne pakietów SDK i bibliotek uruchomieniowych producentów znajdziesz
w sekcji [Licencje](../../licenses.md#nonfree-sdk-and-codec-terms).
