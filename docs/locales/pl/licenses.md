# Licencje

Shrimply to wolne oprogramowanie udostępniane na licencji GNU General Public License
w wersji 3 lub nowszej. Serwer obliczeniowy jest licencjonowany oddzielnie na
licencji GNU Affero General Public License w wersji 3 lub nowszej.

Niektóre opcjonalne funkcje i backendy GPU zależą od pakietów SDK dostawców,
środowisk uruchomieniowych lub wag modeli objętych odrębnymi warunkami
licencyjnymi. Warunki te mają zastosowanie do komponentów stron trzecich i nie
są zastępowane przez licencję GPL ani AGPL programu Shrimply.

## Warunki dotyczące niewolnych pakietów SDK i kodeków

| Komponent | Warunki |
| --- | --- |
| Interfejsy GPU NVIDIA | Funkcje akcelerowane przez GPU korzystają z pakietów firmy NVIDIA: [CUDA Toolkit i sterownika ekranu](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) oraz [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk). Zapoznaj się z warunkami firmy NVIDIA przed kompilacją lub użyciem tych funkcji. |
| RED R3D i Blackmagic RAW | Proces roboczy kodeka i pakiet IPC są objęte licencją MIT. Każdy pakiet SDK dostawcy oraz redystrybuowalne środowisko uruchomieniowe zachowują własne warunki: [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) oraz [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). Zobacz [Niewolne kodeki](editor/integrations/nonfree-codecs.md), aby zapoznać się z konfiguracją. |
| FDK AAC | Opcjonalne kompilacje FDK AAC wiążą się z odrębnymi wymaganiami dotyczącymi not licencyjnych, dostępności kodu źródłowego oraz patentów na mocy [licencji FDK AAC](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). Standardowe eksporty w Shrimply linkują zamiast tego wolną bibliotekę Shrimply AAC. |

## Licencje innych komponentów

- **Serwer obliczeniowy:** [Licencje serwera obliczeniowego](compute-server/licenses.md)
  obejmują AGPLv3, MiniMax H3, IndexTTS, VGGT-1B oraz inne pobierane wagi
  modeli.
- **Ebi:** [Dołączone grafiki i czcionki](ebi/development.md#bundled-artwork-and-fonts)
  obejmują Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX oraz
  czcionki matematyczne KaTeX.

Pełne warunki znajdują się w plikach repozytorium:
[główna licencja](https://github.com/soirihiroka/shrimply/blob/main/LICENSE),
[licencja serwera obliczeniowego](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)
oraz [informacje o oprogramowaniu stron trzecich](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md).
