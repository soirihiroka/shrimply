# Lokalna AI

Shrimply działa lokalnie bez włączonych usług AI. Opcjonalne narzędzia mowy,
generowania, segmentacji, śledzenia kamery oraz OCR działają na własnym
[serwerze obliczeniowym](../../servers/compute-server.md). Aby generować wideo i
dźwięk w chmurze bez hostowania serwera GPU, zobacz [Google AI](google-ai.md).

## Podłączanie serwera wnioskowania

Uruchom [serwer obliczeniowy](../../servers/compute-server.md), dodaj jego adres
URL (na przykład `http://127.0.0.1:27487`) w **Ustawienia → Serwery → Serwery inferencji**, a następnie wybierz aktywne urządzenie w sekcji **Obliczenia**.

## Mowa i głos

| Narzędzie | Jak używać | Backend |
| --- | --- | --- |
| Transkrybuj | Kliknij prawym przyciskiem myszy klip audio lub ścieżkę audio na osi czasu i wybierz **Transkrybuj**, aby wygenerować zsynchronizowane [napisy](../media.md#captions). | Serwer wnioskowania (CUDA lub CPU) |
| Zamiana tekstu na mowę | Na ścieżce audio wybierz **Dodaj → Dodaj klip… → Zamiana tekstu na mowę**, wybierz model oraz opcjonalny klip referencyjny w sekcji Efekt i kliknij **Wygeneruj**. | Serwer wnioskowania (CUDA lub CPU) |
| Generuj mowę | Zaznacz klipy napisów (lub kliknij prawym przyciskiem ścieżkę napisów) i wybierz **Wygeneruj mowę**, aby zsyntetyzować dźwięk dopasowany do czasu trwania każdego napisu. | Serwer wnioskowania (CUDA lub CPU) |
| Zmiana głosu | Dodaj [modyfikator](../effects.md#modifier-catalog) audio Zmiana głosu do klipu audio i wybierz model głosu Pneuma. | Serwer wnioskowania (CUDA lub CPU) |

## Generowanie wideo i dźwięku

Na ścieżce wideo lub audio wybierz **Dodaj → Dodaj klip… → Generowanie wideo**
lub **Generowanie dźwięku**. Wybierz model serwera wnioskowania (CUDA) na karcie
Efekt w Inspektorze, wpisz prompt oraz ewentualne referencyjne klipy mediów i
kliknij **Wygeneruj** (**Wygeneruj ponownie** zastępuje wygenerowany klip).

## Segmentacja, śledzenie i OCR

| Narzędzie | Jak używać | Backend |
| --- | --- | --- |
| Segment Anything 2 | Dodaj rastrowy [modyfikator](../effects.md#three-ways-to-mask) Segment Anything 2 (lub Przezroczyste wypełnienie), umieść punkty pierwszego planu/tła albo ramkę na płótnie podglądu i kliknij **Analizuj**. | Serwer wnioskowania (CUDA lub CPU) |
| Śledzenie kamery 3D | Na [scenie 3D, pliku `.obj` lub klipie Gaussian Splatting](../media.md#3d-content) zmień **Źródło kamery** z Niestandardowe na ścieżkę wizualną, wybierz COLMAP lub VGGT-SLAM i kliknij **Analizuj**. | Serwer wnioskowania (COLMAP: CUDA/CPU; VGGT-SLAM: CUDA) |
| Zaznaczanie tekstu na podglądzie | Wstrzymaj odtwarzanie, kliknij Zaznaczanie tekstu na [lewym pasku podglądu](../index.md#preview-tool-rail) i przeciągnij po tekście w klatce wideo, aby go skopiować (<kbd>Ctrl+C</kbd> / <kbd>⌘C</kbd>). | Serwer wnioskowania (CUDA lub CPU) |
