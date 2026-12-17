# Integracje

Konfiguruj zewnętrzne aplikacje, backendy AI, dekodery RAW z kamer oraz
podpowiedzi kodu w sekcji **Ustawienia → Integracje** (aby zainstalować
`shrimply` i `ebi` w zmiennej `PATH`, zobacz [CLI](cli.md)):

- [Blender](integrations/blender.md): renderuj sceny `.blend` bezpośrednio na ścieżkach wideo i wybieraj sceny, warstwy widoku oraz kamery w Inspektorze.
- [Manim](integrations/manim.md): uruchamiaj sceny ManimGL w języku Python na osi czasu i udostępniaj parametry jako kontrolki w Inspektorze.
- [Niewolne kodeki](integrations/nonfree-codecs.md): dekoduj klipy RED R3D (`.r3d`) i Blackmagic RAW (`.braw`) na komputerach stacjonarnych.
- [Lokalne AI](integrations/local-ai.md): transkrypcja i synteza mowy, konwersja głosu, generowanie wideo i dźwięku, segmentacja SAM 2, śledzenie kamery 3D oraz OCR podglądu za pośrednictwem własnego [serwera wnioskowania](../servers/compute-server.md).
- [Google AI](integrations/google-ai.md): chmurowe generowanie wideo i dźwięku za pomocą klucza API Google AI.
- [GitHub Copilot](integrations/copilot.md): podpowiedzi w linii dla [wyrażeń właściwości](../ebi/expressions.md) i plików `.ebi` w edytorze Źródła.

## Zaufanie do źródeł

Pliki Blender i Manim wykonują kod z uprawnieniami Twojego konta użytkownika,
dlatego Shrimply prosi o zatwierdzenie przed inspekcją lub renderowaniem
niezaufanej ścieżki:

- **Zaufaj N plikom** zatwierdza te dokładne ścieżki plików również dla przyszłych edycji.
- **Zaufaj N folderom** zatwierdza wszystko wewnątrz tych folderów, w tym nowo utworzone pliki.

Zatwierdzenia są przechowywane w **Ustawienia → Zaufanie** (Zaufane źródła), a
nie wewnątrz plików projektu `.shrimp`; przeniesienie pliku poza zaufaną ścieżkę
ponownie wyświetla monit. Zaufanie obejmuje wszystko, co dany plik importuje lub
uruchamia. Nie jest to piaskownica, więc zatwierdzaj wyłącznie pliki, które
kontrolujesz lub którym ufasz.

[Sceny Ebi](../ebi/quickstart.md) (`.ebi`) działają wewnątrz ograniczonego
interpretera Ebi bez uruchamiania zewnętrznych programów.
