# Edycja

Utwórz projekt, ustaw rozmiar płótna i liczbę klatek na sekundę, a następnie
dodaj media na oś czasu.

## Obszar roboczy

**Podgląd** pokazuje montaż. **Oś czasu** służy do układania klipów. Zaznacz
klip, aby zmienić jego ustawienia w **inspektorze**.

## Ścieżki

| Ścieżka | Zawartość |
| --- | --- |
| Wideo | Nagrania, obrazy, tekst i generowane wizualizacje. Wyższe ścieżki rysują się nad niższymi. |
| Dźwięk | Dźwięk, nagrania i generowana mowa. |
| Napisy | Zsynchronizowane w czasie napisy, które można wyrenderować lub [wyeksportować osobno](#captions-and-plain-text). |
| Komentarze | Notatki na osi czasu wykluczone z podglądu i eksportu. |

## Edycja na osi czasu

- Przeciągnij klip, aby go przesunąć. Przeciągnij krawędź, aby go przyciąć.
- Naciśnij <kbd>S</kbd>, aby podzielić na pozycji głowicy odtwarzania, lub <kbd>Q</kbd>, aby przyciąć z przesunięciem (ripple-trim).
- Użyj opcji **Grupuj**, aby przesuwać powiązane klipy razem, lub **Zwiń sekwencję**,
  aby zagnieździć je na osi czasu.

## Media i obsługiwane formaty

Przesuń głowicę odtwarzania do wybranego czasu początkowego, zaznacz ścieżkę
docelową i kliknij <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="Dodaj"> **Dodaj**
w kontrolkach tej ścieżki, aby wybrać
<img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/document-open-symbolic.svg" alt="Importuj"> **Importuj media…**
lub **Importuj napisy…**, albo przeciągnij pliki bezpośrednio na oś czasu. Jeśli
zaznaczonych jest kilka ścieżek danego typu, plik trafi na wszystkie z nich.

Pliki wideo i dźwiękowe można importować wyłącznie na ścieżki wideo lub dźwiękowe.
Pliki WebVTT można importować wyłącznie na ścieżki napisów. Import plików MKV
i WebM prosi o potwierdzenie przed bezstratnym remuksowaniem do formatu MP4
w katalogu pliku źródłowego. Istniejący plik MP4 nigdy nie jest nadpisywany.
Oś czasu korzysta z nowego pliku MP4, a po udanym imporcie okno dialogowe pozwala
zachować lub usunąć oryginał (domyślną opcją jest zachowanie; anulowanie lub
błąd nigdy go nie usuwa).

### Obsługiwane formaty

| Typ | Formaty |
| --- | --- |
| Kontenery wideo na osi czasu | MP4 i MOV |
| Pliki wideo wymagające remuksowania | MKV i WebM. Shrimply kopiuje skompresowane strumienie do pliku MP4 i wstawia ten plik. Import nie powiedzie się w przypadku niekompatybilnych kodeków, załączników lub dodatkowych danych pakietów, takich jak przezroczystość VP9 w WebM. |
| Kodeki wideo | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 oraz inne kodeki obsługiwane przez dekoder sprzętowy FFmpeg aktywnego backendu GPU |
| Kamera RAW (opcjonalny dodatek) | Blackmagic RAW (`.braw`) i RED (`.r3d`) za pośrednictwem [Niewolnych kodeków](integrations/nonfree-codecs.md) |
| Obrazy i dokumenty | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG i PDF |
| Dźwięk | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus i WAV |
| Napisy | WebVTT |
| Obrazy warstwowe | PSD i Krita |
| Treści 3D | OBJ, GLB i PLY |
| Sceny zewnętrzne i proceduralne | [Blender](integrations/blender.md), [Manim](integrations/manim.md) i [Ebi](#ebi-clips) |

Odtwarzanie i dekodowanie wideo wymaga obsługiwanego GPU. Zobacz
[wymagania platformowe](install.md). Aby przekonwertować istniejące osie czasu
z innych edytorów, zobacz [Import](import.md).

### Klipy Ebi

Przeciągnij plik `.ebi` na ścieżkę wideo (akceptowane jest również starsze
rozszerzenie `.sanim`). Zapisanie skryptu, zaimportowanego modułu lub pliku
danych odświeża klip. Wydłuż klip, jeśli animacja stanie się dłuższa. Wartości
udostępnione za pomocą [`reflect(...)`](../ebi/variables.md#reflected-inputs)
pojawiają się w inspektorze.

W interfejsie CLI użyj `shrimply ebi get --help` oraz
`shrimply ebi set --help`, aby sprawdzić lub zmienić odzwierciedlone parametry.

### Tworzenie i nagrywanie mediów

- **Utwórz media:** Użyj przycisku **Dodaj** w pustym miejscu na ścieżce. Nowe
  elementy zatrzymują się przed następnym klipem. Synteza mowy i generowanie
  wideo wymagają [serwera obliczeniowego](../compute-server/install.md).
- **Nagrywanie ekranu:** Na ścieżce wideo otwiera systemowy wybór źródła
  przechwytywania i zatrzymuje się przed następnym klipem na tej ścieżce.
- **Mikrofon:** Na ścieżce dźwiękowej nagrywa z domyślnego wejścia.

Odtwarzanie postępuje podczas nagrywania, a nagrany klip zaczyna się od
pierwotnej pozycji głowicy odtwarzania.

## Modyfikatory, klatki kluczowe i przejścia

Modyfikatory wykonują się od góry do dołu. Zaznacz klip, aby zobaczyć dostępne
dla niego modyfikatory w inspektorze. Użyj **Wklej modyfikatory**, aby ponownie
wykorzystać skopiowany stos na innym klipie.

- **Klatki kluczowe i animacja:** Dodaj klatkę kluczową w pozycji głowicy
  odtwarzania, a następnie użyj wykresu klatek kluczowych, aby dostosować czas
  i łagodzenie (easing). Do animacji proceduralnej użyj
  [wyrażeń właściwości](../ebi/expressions.md).
- **Odtwarzanie:** Użyj **Opcje → Odtwarzanie → Klatki na sekundę**, aby
  ograniczyć częstotliwość aktualizacji klipu wizualnego i jego właściwości
  sterowanych klatkami kluczowymi. Wybierz **Natywna**, aby użyć zwykłego tempa
  źródła. Limit obowiązuje w podglądzie i eksporcie, a wykres klatek kluczowych
  zachowuje swój rozkład czasu na osi czasu. Panel Odtwarzanie oferuje także
  regulację prędkości i powtarzania tam, gdzie jest to obsługiwane.
- **Modyfikatory wideo:** Modyfikatory wektorowe działają na ścieżkach (krzywych),
  a modyfikatory rastrowe na pikselach. Modyfikator konwertujący między tymi
  dwoma typami zmienia zestaw modyfikatorów, które mogą następować po nim.
- **Przejścia:** Przeciągnij do wewnątrz z **lewego górnego** lub **prawego
  górnego** rogu klipu wideo lub dźwiękowego, aby dodać zanikanie początkowe
  lub końcowe, i przeciągnij wewnętrzny uchwyt, aby zmienić jego rozmiar. Aby
  dodać przejście między klipami, kliknij **górę cięcia** w miejscu, gdzie dwa
  klipy stykają się na tej samej ścieżce (najpierw usuń oddzielne zanikania na
  krawędziach), przeciągnij dowolny z zewnętrznych uchwytów, aby zmienić rozmiar,
  lub kliknij go, aby edytować ustawienia w inspektorze.

## Eksport

<span id="export-types"></span>

### Wideo i animacja

| Kodek wideo | Typy plików | Enkodery sprzętowe | Przezroczystość |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux i Windows), VA-API (AMD i Intel na Linuksie), VideoToolbox (macOS), MediaCodec (Android) | Nie |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux i Windows) | Nie |
| VP8 | MKV, WebM, AVI | Tylko CPU | MKV i WebM |
| VP9 | MP4, MKV, WebM, AVI | Tylko CPU | MKV i WebM |
| ProRes | MOV, MKV, AVI | Tylko CPU | Profile 4444 i 4444 XQ |
| PNG | MOV, MKV, AVI | Tylko CPU | Tak |
| QuickTime Animation | MOV | Tylko CPU | Tak |
| FFV1 | MP4, MOV, MKV, AVI | Tylko CPU | Tak |
| Animowany PNG | APNG | Tylko CPU | Tak |
| GIF | GIF | Tylko CPU | Tło z wartością alfa poniżej 128 |

Dostępność enkoderów zależy od kompilacji i urządzenia. H.264, H.265 i AV1
mają także enkodery programowe. Android może używać programowych enkoderów
MediaCodec dla H.264 i H.265, jeśli urządzenie je udostępnia.

### Dźwięk

| Kodek dźwięku | Samodzielne pliki dźwiękowe | Kontenery wideo |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | Brak | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | Brak | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16-bit) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

### Napisy i zwykły tekst

| Format lub opcja | Wynik |
| --- | --- |
| **YTT** | Style YouTube, rozmieszczenie, adnotacje ruby i fragmenty zsynchronizowane w czasie. |
| **ASS** | Style, rozmieszczenie, obrót i stopniowe pojawianie się w czasie. Tekst pionowy staje się poziomy. |
| **WebVTT** | Wyróżnienia, adnotacje ruby, znaczniki czasu wewnątrz napisu, obsługiwany CSS i rozmieszczenie. Tekst obrócony staje się poziomy. |
| **SRT** | Tekst i wyróżnienia. Adnotacje ruby przyjmują postać `base (annotation)`. |
| **TXT** | Tekst napisów z podziałami wierszy i pustymi wierszami między kolejnymi napisami. |
| **Ścieżki** | Scalanie włączonych ścieżek lub eksport jednego pliku na ścieżkę jako `name-track-N.extension`. Puste napisy są pomijane. |

<span id="command-line-rendering"></span>
Informacje o renderowaniu bez interfejsu graficznego z terminala znajdziesz w sekcji [CLI](cli.md#render-a-project).
