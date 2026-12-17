# Licencje

Shrimply to wolne oprogramowanie udostępniane na licencji GNU General Public
License w wersji 3 lub nowszej. [Serwer obliczeniowy](servers/compute-server.md)
jest licencjonowany oddzielnie na licencji GNU Affero General Public License w
wersji 3 lub nowszej.

Opcjonalne backendy GPU, kodeki i pobierane wagi modeli mają własne warunki
licencyjne, które mają zastosowanie do tych komponentów stron trzecich i nie są
zastępowane przez licencję GPL ani AGPL programu Shrimply.

## Warunki dotyczące niewolnych pakietów SDK i kodeków

| Komponent | Warunki |
| --- | --- |
| Interfejsy GPU NVIDIA | Funkcje akcelerowane przez GPU korzystają z pakietów firmy NVIDIA: [CUDA Toolkit i sterownika ekranu](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) oraz [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk). Zapoznaj się z warunkami firmy NVIDIA przed kompilacją lub użyciem tych funkcji. |
| RED R3D i Blackmagic RAW | Proces roboczy kodeka i pakiet IPC są objęte licencją MIT. Każdy pakiet SDK dostawcy oraz redystrybuowalne środowisko uruchomieniowe zachowują własne warunki: [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) oraz [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). Zobacz [Niewolne kodeki](editor/integrations/nonfree-codecs.md), aby zapoznać się z konfiguracją. |
| FDK AAC | Opcjonalne kompilacje FDK AAC wiążą się z odrębnymi wymaganiami dotyczącymi not licencyjnych, dostępności kodu źródłowego oraz patentów na mocy [licencji FDK AAC](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). Standardowe eksporty w Shrimply linkują zamiast tego wolną bibliotekę Shrimply AAC. |

## Serwer obliczeniowy i wagi modeli

Sam serwer obliczeniowy jest udostępniany na licencji GNU Affero General Public
License w wersji 3 lub nowszej
([compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)).
Pobierane wagi modeli firm trzecich zachowują własne umowy licencyjne:

<a id="minimax-h3-license"></a>

### MiniMax H3

Wagi generowania wideo MiniMax H3 podlegają umowie **MiniMax H3 Community
License Agreement**. Korzystanie z nich jest ograniczone do właściwego
terytorium (Applicable Territory, które wyklucza Unię Europejską, Wielką
Brytanię, Koreę Południową oraz Stany Zjednoczone), z dodatkowymi ograniczeniami
dotyczącymi użytkowania, dystrybucji oraz wykorzystania komercyjnego. Przeczytaj
[źródłową licencję MiniMax H3](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)
przed pobraniem modelu.

<a id="indextts-license"></a>

### IndexTTS

Modele IndexTTS 2 i 2.5 podlegają umowie **bilibili Model Use License Agreement**.
Przeczytaj umowę przed pobraniem modeli:

- [Źródłowa licencja IndexTTS](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Kopia dołączona do Shrimply](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

Wagi modeli VGGT_SPARK i VGGT-1B są udostępniane na licencji **Creative Commons
Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)**.

### Inne modele i informacje prawne

Dodatkowe wagi modeli i zależności — w tym SAM 2.1 (Apache 2.0),
PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause),
SALAD (GPLv3) oraz Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)) — są
wymienione w pliku
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).

## Dołączone grafiki i czcionki Ebi

Ebi dołącza katalogi ikon i czcionki matematyczne stron trzecich na licencjach
open source; zobacz [Rozwój Ebi](ebi/development.md#bundled-artwork-and-fonts),
aby znaleźć linki do informacji licencyjnych dla Microsoft Fluent UI System
Icons, Google Material Symbols, RaTeX oraz czcionek KaTeX, a pełne warunki
znajdziesz w plikach repozytorium:
[główna licencja](https://github.com/soirihiroka/shrimply/blob/main/LICENSE)
oraz [informacje o oprogramowaniu stron trzecich](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md).
