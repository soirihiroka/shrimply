# Licencje serwera obliczeniowego

Sam serwer obliczeniowy jest udostępniany na licencji GNU Affero General Public
License w wersji 3 lub nowszej. Zobacz
[compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE).

Akceleracja GPU opiera się na zestawie NVIDIA
[CUDA Toolkit oraz sterowniku ekranu](https://docs.nvidia.com/cuda/eula/). Serwer
pobiera również na żądanie wagi modeli firm trzecich. Wagi te zachowują własne
warunki licencyjne i nie są objęte licencją AGPL serwera.

## Licencje modeli z ograniczeniami

<a id="minimax-h3-license"></a>

### MiniMax H3

Wagi generowania wideo MiniMax H3 podlegają umowie **MiniMax H3 Community
License Agreement**. Korzystanie z nich jest ograniczone do właściwego terytorium
(Applicable Territory), co wyklucza Unię Europejską, Wielką Brytanię, Koreę
Południową oraz Stany Zjednoczone, z dodatkowymi ograniczeniami dotyczącymi
użytkowania, dystrybucji oraz wykorzystania komercyjnego. Przeczytaj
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

## Inne dołączone modele i informacje prawne

Dodatkowe wagi modeli i zależności — w tym SAM 2.1 (Apache 2.0),
PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause),
SALAD (GPLv3) oraz Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)) — są
uwzględnione w pliku
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).
