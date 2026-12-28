# Eksport

Kliknij **Eksportuj** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) na pasku nagłówka, aby
wyrenderować oś czasu do plików wideo, animacji, dźwięku lub napisów. Aby
wyeksportować edytowalną oś czasu dla innego edytora wideo, zobacz
[Wymiana osi czasu](interchange.md).

<span id="export-types"></span>

## Wideo i animacja

Wszystkie kodeki wideo z wyjątkiem GIF, Animated PNG, PNG, QuickTime Animation i
FFV1 wymagają parzystej szerokości i wysokości płótna (podzielnych przez 2).

| Kodek wideo | Kontenery | Enkodery sprzętowe | Przezroczystość |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux i Windows), Intel Quick Sync i AMD AMF (Windows), VA-API (AMD i Intel na Linuksie), VideoToolbox (macOS), MediaCodec (Android), WebCodecs (przeglądarka) | Nie |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux i Windows), Intel Quick Sync i AMD AMF (Windows), WebCodecs (przeglądarka) | Nie |
| VP8 | MKV, WebM, AVI | CPU (oraz WebCodecs tam, gdzie jest obsługiwany) | MKV i WebM (desktop) |
| VP9 | MP4, MKV, WebM, AVI | CPU (oraz WebCodecs tam, gdzie jest obsługiwany) | MKV i WebM (desktop) |
| ProRes | MOV, MKV, AVI | Tylko CPU | Profile 4444 i 4444 XQ |
| PNG | MOV, MKV, AVI | Tylko CPU | Tak |
| QuickTime Animation | MOV | Tylko CPU | Tak |
| FFV1 | MP4, MOV, MKV, AVI | Tylko CPU | Tak |
| Animated PNG | APNG | Tylko CPU | Tak |
| GIF | GIF | Tylko CPU | Kanał alfa tła poniżej `128` |

H.264, H.265 i AV1 zawierają również zapasowe enkodery CPU w wersji desktopowej,
a Android może przełączyć się na programowe enkodery MediaCodec, gdy urządzenie
je udostępnia. W [edytorze przeglądarkowym](web.md) okno eksportu weryfikuje
rozdzielczość i liczbę klatek na sekundę względem możliwości WebCodecs
przeglądarki przed rozpoczęciem kodowania.

### Eksport pojedynczej klatki

Aby zapisać nieruchomy obraz PNG z bieżącej pozycji głowicy odtwarzania bez
otwierania okna Eksportu, kliknij prawym przyciskiem myszy klip wideo lub
ścieżkę wideo na osi czasu i wybierz **Kopiuj klatkę** albo **Zapisz klatkę…**.

## Dźwięk

Aby bezpośrednio wyeksportować zaznaczone klipy dźwiękowe, kliknij je prawym
przyciskiem myszy na osi czasu i wybierz **Eksportuj audio…**, albo wybierz
format wyłącznie dźwiękowy w głównym oknie **Eksport**:

| Kodek audio | Samodzielne pliki audio | Kontenery wideo |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | Brak | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | Brak | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16-bit) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

## Napisy i zwykły tekst

Kontenery wideo mogą bezpośrednio osadzać strumienie napisów (`MOV_TEXT` w
MP4/MOV, `WebVTT` w WebM, `SubRip` w MKV), albo można wyeksportować samodzielne
pliki napisów:

| Format lub opcja | Wynik |
| --- | --- |
| YTT | Style YouTube, rozmieszczenie, adnotacje ruby i fragmenty zsynchronizowane w czasie. |
| ASS | Style, rozmieszczenie, obrót i stopniowe pojawianie się w czasie (tekst pionowy staje się poziomy). |
| WebVTT | Wyróżnienia, adnotacje ruby, znaczniki czasu wewnątrz napisu, obsługiwany CSS i rozmieszczenie (tekst obrócony staje się poziomy). |
| SRT | Tekst i wyróżnienia (adnotacje ruby przyjmują postać `base (annotation)`). |
| TXT | Zwykły tekst z podziałami wierszy i pustymi wierszami między kolejnymi napisami. |
| Ścieżki | Scalanie włączonych ścieżek w jeden plik lub eksport `name-track-N.ext` na ścieżkę (puste napisy są pomijane). |

<span id="command-line-rendering"></span>
Informacje o renderowaniu bez interfejsu graficznego z terminala znajdziesz w sekcji [CLI](cli.md#render-a-project).
