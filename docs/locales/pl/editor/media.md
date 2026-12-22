# Media

## Dodawanie plików i obsługiwane formaty

Przeciągnij pliki na [Oś czasu](timeline.md) lub do Zasobnika mediów albo
zaznacz ścieżkę i wybierz **Dodaj → Importuj media…** (lub **Importuj napisy…**
na ścieżce napisów). Pliki wideo i dźwiękowe trafiają na ścieżki wideo lub
dźwiękowe, a pliki WebVTT — na ścieżki napisów.

### Wklejanie linków do multimediów

W wersji komputerowej wklej link na osi czasu i wybierz **Wklej tekst** lub **Wklej multimedia**. Zaimportowany plik zachowa adres URL źródła. YouTube i X korzystają z lokalnej instalacji [yt-dlp](https://github.com/yt-dlp/yt-dlp#update). Aktualizuj ją za pomocą menedżera pakietów. W przypadku stron Pixabay wybierz plik do pobrania w przeglądarce.

### Remuksowanie MKV i WebM

Otwarcie pliku `.mkv` lub `.webm` wyświetla prośbę o potwierdzenie przed
bezstratnym skopiowaniem jego strumieni do nowego pliku `.mp4` w tym samym
folderze (istniejące pliki `.mp4` nigdy nie są nadpisywane). Po wstawieniu
okno dialogowe pozwala zachować lub usunąć oryginalny plik; domyślnym wyborem
jest zachowanie, a anulowanie lub błąd nigdy nie usuwa oryginału. Plików z
niezgodnymi kodekami, załącznikami lub pakietami kanału alfa VP9 nie można
remuksować.

### Obsługiwane formaty

| Kategoria | Formaty |
| --- | --- |
| Kontenery wideo na osi czasu | MP4 i MOV |
| Remuksowane wejścia wideo | MKV i WebM (kopiowane bezstratnie do MP4 podczas importu) |
| Kodeki wideo | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 oraz kodeki obsługiwane przez sprzętowy dekoder FFmpeg aktywnego backendu GPU |
| Kamera RAW (dodatek desktopowy) | RED R3D (`.r3d`) i Blackmagic RAW (`.braw`) przez [Niewolne kodeki](integrations/nonfree-codecs.md) |
| Obrazy i dokumenty | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG i PDF |
| Grafika wielowarstwowa | Photoshop (`.psd`) i Krita (`.kra`, statyczne lub animowane) |
| Dźwięk | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus i WAV |
| Napisy | WebVTT (`.vtt`) |
| Treści 3D | OBJ, GLB, PLY i 3D Gaussian Splatting |
| Sceny proceduralne i zewnętrzne | [Ebi](#ebi-clips) (`.ebi` / `.sanim`), [Blender](integrations/blender.md) (`.blend`) i [Manim](integrations/manim.md) (`.py`) |

Aby przekonwertować projekty z innych edytorów wideo, zobacz [Import](import.md).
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

Zaimportuj pliki `.obj`, `.glb`, `.ply` lub 3D Gaussian Splatting na ścieżkę
wideo albo utwórz pustą scenę przez **Dodaj → Dodaj klip… → Scena 3D**. W
scenach `.obj` dodawaj światła, płaszczyzny podłoża i bryły podstawowe 3D za
pomocą [modyfikatorów Sceny 3D](effects.md#modifier-catalog). Aby dopasować
kamerę 3D do nagrań na żywo z innej ścieżki, zobacz
[śledzenie kamery 3D](integrations/local-ai.md#segmentation-tracking-and-ocr).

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
