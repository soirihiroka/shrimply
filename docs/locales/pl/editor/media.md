# Media

## Dodawanie plików i obsługiwane formaty

Przeciągnij pliki na [Oś czasu](timeline.md) lub do Zasobnika mediów albo
zaznacz ścieżkę i wybierz **Dodaj → Importuj media…** (lub **Importuj napisy…**
na ścieżce napisów). Pliki wideo i dźwiękowe trafiają na ścieżki wideo lub
dźwiękowe, a pliki WebVTT — na ścieżki napisów.

### Wklejanie linków do multimediów

Na komputerze wklej link wideo z YouTube lub X (Twitter) albo bezpośredni link do pliku Pixabay na oś czasu. **Wklej tekst** wstawia oryginalny tekst w pozycji głowicy odtwarzania. **Wklej multimedia** importuje jeden plik w tym miejscu i zapisuje publiczny link w polu **Adres URL źródła** w Zasobniku mediów. Projekty współdzielone przesyłają zaimportowany plik w ramach zwykłej synchronizacji.

- **YouTube i X** używają [pliku wykonywalnego yt-dlp](https://github.com/yt-dlp/yt-dlp#installation) z Twojego PATH. Aby użyć konkretnej instalacji, wpisz jej ścieżkę bezwzględną w **Ustawienia → Integracje → yt-dlp**. Flatpak używa instalacji hosta. Zainstaluj FFmpeg, aby łączyć dźwięk i obraz. Aby uzyskać pełną obsługę YouTube, zainstaluj [yt-dlp-ejs i obsługiwane środowisko uruchomieniowe](https://github.com/yt-dlp/yt-dlp/wiki/EJS), takie jak Deno lub Node.js. Oficjalne pliki wykonywalne yt-dlp zawierają yt-dlp-ejs. Shrimply ignoruje osobiste pliki konfiguracyjne yt-dlp i importuje pojedynczy nagrany film.
- **Pixabay** obsługuje bezpośrednie pliki multimedialne w domenie `cdn.pixabay.com` oraz linki pobierania pod `pixabay.com/get/`. Stron elementów Pixabay nie można importować jako mediów.

Shrimply uruchamia zainstalowany yt-dlp przy każdym wklejeniu mediów z YouTube lub X. Jeśli serwis ulegnie zmianie, [zaktualizuj yt-dlp](https://github.com/yt-dlp/yt-dlp#update) za pomocą menedżera pakietów użytego do instalacji lub uruchom `yt-dlp -U` w przypadku oficjalnej samodzielnej binarki. Możesz nadal korzystać z tej samej wersji Shrimply.

### Remuksowanie MKV i WebM

Pliki MKV i WebM możesz dodawać bezpośrednio na oś czasu. Gdy [importujesz oś czasu](interchange.md) z innego edytora, Shrimply kopiuje strumienie do kompatybilnego pliku MP4 lub MKV. Oryginał pozostaje na miejscu. Jeśli kopiowanie spowodowałoby utratę ścieżki, kanału alfa lub dodatkowych danych pakietów, import zostaje zatrzymany.

### Obsługiwane formaty

| Kategoria | Formaty |
| --- | --- |
| Kontenery wideo na osi czasu | MP4, MOV, MKV, WebM |
| Kodeki wideo | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 oraz kodeki obsługiwane przez sprzętowy dekoder FFmpeg aktywnego backendu GPU |
| Kamera RAW (dodatek desktopowy) | RED R3D (`.r3d`) i Blackmagic RAW (`.braw`) przez [Niewolne kodeki](integrations/nonfree-codecs.md) |
| Obrazy i dokumenty | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG i PDF |
| Grafika wielowarstwowa | Photoshop (`.psd`) i Krita (`.kra`, statyczne lub animowane) |
| Dźwięk | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus i WAV |
| Napisy | WebVTT (`.vtt`) |
| Treści 3D | OBJ, GLB, PLY i 3D Gaussian Splatting |
| Sceny proceduralne i zewnętrzne | [Ebi](#ebi-clips) (`.ebi` / `.sanim`), [Blender](integrations/blender.md) (`.blend`) i [Manim](integrations/manim.md) (`.py`) |

Aby przekonwertować projekty z innych edytorów wideo, zobacz [Import](interchange.md).
Informacje o generowanych klipach mowy, wideo i dźwięku znajdziesz w sekcjach
[Lokalna AI](integrations/local-ai.md) oraz [Google AI](integrations/google-ai.md).

## Krita i obrazy warstwowe

Klipy PSD i `.kra` udostępniają w Inspektorze osobne przełączniki widoczności
każdej warstwy. Animowane pliki `.kra` korzystają z liczby klatek na sekundę i
zakresu odtwarzania zapisanych w programie Krita, łącznie z ostatnią klatką:

- Otwórz **Krita → Tryb** w Inspektorze, aby przełączać między **Wideo**
  (odtwarza klatki rysunkowe, klatki kluczowe krycia i animowane maski
  Swobodnej transformacji) a **Pojedyncza klatka** (zamraża klatkę i maskę
  transformacji aktywne podczas zapisu pliku, zachowując długość klipu i
  przełączniki warstw).
- Łącza audio z programu Krita są ignorowane (zaimportuj pliki ścieżki
  dźwiękowej osobno na ścieżkę dźwiękową). Maski wypaczenia (warp), klatki
  (cage), skraplania (liquify) i siatki (mesh) nie są obsługiwane.

## Klipy Ebi

Przeciągnij plik `.ebi` na ścieżkę wideo lub utwórz osadzony skrypt przez
**Zasobnik mediów → + → Nowy plik Ebi** (starsze pliki `.sanim` również
działają). Zapisanie skryptu, zaimportowanego modułu lub pliku danych
automatycznie przeładowuje klip:

- Wartości zadeklarowane przez [`reflect(...)`](../ebi/variables.md#reflected-inputs)
  pojawiają się jako kontrolki Inspektora w karcie Efekt, a wartości `export` /
  `sig` łączą klipy w sekcji Signals (lub przez `shrimply ebi get` i
  `shrimply ebi set`).
- Przełącz na **Źródło** w Inspektorze, aby edytować skrypt (i przełącz
  **Podgląd**, aby odtworzyć izolowaną scenę), lub otwórz
  [Zakresy](index.md#scopes-and-audio-monitor), aby przeglądać na żywo Drzewo
  elementów Ebi i wskazywać elementy na płótnie.
- Nazwane znaczniki [`wait_until("cue", at=...)`](../ebi/animation.md#sync-with-narration)
  pojawiają się wzdłuż dolnej krawędzi klipu. Przeciągnij znacznik poziomo na
  osi czasu (lub edytuj jego znacznik czasu w Inspektorze), aby dopasować pauzy
  do narracji bez przesuwania późniejszych znaczników.

## Treści 3D

Zaimportuj pliki `.obj`, `.glb`, `.ply` lub 3D Gaussian Splatting na ścieżkę wideo albo utwórz pustą scenę przez **Dodaj → Dodaj klip… → Scena 3D**. W scenach `.obj` dodawaj światła, płaszczyzny podłoża i prymitywy 3D za pomocą [modyfikatorów Sceny 3D](effects.md#modifier-catalog). Aby dopasować kamerę 3D do materiału filmowego na innej ścieżce, zobacz [śledzenie kamery 3D](integrations/local-ai.md#segmentation-tracking-and-ocr).

Wybierz klip Sceny 3D i otwórz **Styl renderowania → Renderer sceny**, aby wybrać sposób rysowania sceny w podglądzie i eksporcie. **Śledzenie promieni** jest ustawieniem domyślnym. Obsługuje wszystkie typy kamer, oświetlenie środowiskowe, płaszczyzny podłoża, cienie, odbicia oraz shadery PBR, Toon i Depth.

Przy kamerze perspektywicznej lub ortograficznej wybierz **Rasteryzacja** dla siatek z testowaniem głębi, kształtów 3D i tekstu 3D. Ten tryb używa oświetlenia rozproszonego, kolorów wierzchołków i tekstur koloru bazowego. Dla śledzonej kamery projekcja musi pozostać perspektywiczna przez cały klip. Przełącz z powrotem na **Śledzenie promieni**, aby przywrócić zapisane ustawienia ray tracingu.

## Napisy

Dodaj ścieżkę napisów i przeciągnij plik `.vtt` (**Dodaj → Importuj napisy…**),
utwórz napisy ręcznie lub wykonaj transkrypcję ścieżki dźwiękowej za pomocą
[rozpoznawania mowy Lokalnej AI](integrations/local-ai.md#speech-and-voice):

- Zaznacz klip napisów, aby w karcie **Tekst** edytować jego treść i kierunek
  pisma (Poziomy, Pionowy RTL, Pionowy LTR, Obrócony LTR, Obrócony RTL).
- W karcie **Efekt** włącz nadpisania Układu i Wyglądu dla pojedynczego klipu
  (czcionka, skala, kolory tekstu/tła i styl krawędzi).
- Ustaw globalny rozmiar czcionki i tło napisów w projekcie w **Ustawienia →
  Wygląd**, znaczniki języka ścieżki w **Ścieżka**, a opcje wyjściowe napisów w
  sekcji [Eksport](export.md#captions-and-plain-text).
