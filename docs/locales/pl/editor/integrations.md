# Integracje

Konfiguruj aplikacje zewnętrzne, silniki AI, dekodery camera RAW oraz uzupełnianie kodu w **Ustawienia → Integracje** (aby zainstalować `shrimply` i `ebi` w `PATH`, zobacz [CLI](cli.md)):

- [Wklejanie linków do mediów](media.md#pasting-media-links) pozwala importować z YouTube i X za pomocą yt-dlp lub importować bezpośredni link do pliku Pixabay.
- [Blender](integrations/blender.md): renderuj sceny `.blend` bezpośrednio na ścieżkach wideo oraz wybieraj sceny, warstwy widoku i kamery w Inspektorze (tylko lokalne projekty desktopowe; niekompatybilne z [Project Server](../servers/project-server.md)).
- [Manim](integrations/manim.md): uruchamiaj sceny ManimGL w języku Python na osi czasu i udostępniaj parametry jako kontrolki w Inspektorze (tylko lokalne projekty desktopowe; niekompatybilne z [Project Server](../servers/project-server.md)).
- [Kodeki niewolne](integrations/nonfree-codecs.md): dekoduj klipy RED R3D (`.r3d`) i Blackmagic RAW (`.braw`) na komputerze.
- [Lokalne AI](integrations/local-ai.md): transkrypcja i synteza mowy, konwersja głosu, generowanie wideo i dźwięku, segmentacja SAM 2, śledzenie kamery 3D oraz OCR podglądu przez własny [Serwer inferencji](../servers/compute-server.md).
- [Google AI](integrations/google-ai.md): chmurowe generowanie wideo i dźwięku przy użyciu klucza API Google AI.
- [GitHub Copilot](integrations/copilot.md): podpowiedzi w tekście dla [wyrażeń właściwości](../ebi/expressions.md) oraz plików `.ebi` w edytorze kodu źródłowego.

## Zaufanie do źródeł

Pliki Blender i Manim wykonują kod z uprawnieniami Twojego konta użytkownika,
dlatego Shrimply prosi o zatwierdzenie przed inspekcją lub renderowaniem
niezaufanej ścieżki:

- **Zaufaj N plikom** zatwierdza te dokładne ścieżki plików również dla przyszłych edycji.
- **Zaufaj N folderom** zatwierdza wszystko wewnątrz tych folderów, w tym nowo utworzone pliki.

Zatwierdzenia są przechowywane w **Ustawienia → Zaufanie** (Zaufane źródła), a
nie wewnątrz plików projektu `.shrimplydb`; przeniesienie pliku poza zaufaną ścieżkę
ponownie wyświetla monit. Zaufanie obejmuje wszystko, co dany plik importuje lub
uruchamia. Nie jest to piaskownica, więc zatwierdzaj wyłącznie pliki, które
kontrolujesz lub którym ufasz.

[Sceny Ebi](../ebi/quickstart.md) (`.ebi`) działają wewnątrz ograniczonego
interpretera Ebi bez uruchamiania zewnętrznych programów.
