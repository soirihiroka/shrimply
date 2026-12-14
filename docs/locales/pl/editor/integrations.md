# Integracje

Shrimply integruje się z zewnętrznymi aplikacjami, kodekami oraz narzędziami
deweloperskimi konfigurowanymi w **Ustawienia → Integracje**:

- **[Blender](integrations/blender.md)** — renderuj sceny `.blend` bezpośrednio na osi czasu.
- **[Manim](integrations/manim.md)** — uruchamiaj sceny ManimGL w języku Python i udostępniaj parametry w inspektorze.
- **[Niewolne kodeki](integrations/nonfree-codecs.md)** — dekoduj klipy Blackmagic RAW (`.braw`) i RED (`.r3d`).
- **[GitHub Copilot](integrations/copilot.md)** — podpowiedzi w tekście dla wyrażeń właściwości i samodzielnych plików Ebi na karcie Kod.
- **[CLI](cli.md)** — zainstaluj polecenia `shrimply` i `ebi` w zmiennej `PATH`.

## Zaufanie do źródeł

Pliki Blender i Manim mogą wykonywać dowolny kod z uprawnieniami Twojego konta
użytkownika. Shrimply wyświetla monit przed inspekcją lub renderowaniem pliku,
którego jeszcze nie zatwierdzono. Dostępne opcje to **Anuluj**, **Zaufaj N plikom**
oraz **Zaufaj N folderom**.

- **Zaufaj N plikom** obejmuje późniejsze edycje pod tymi dokładnymi ścieżkami.
- **Zaufaj N folderom** obejmuje wszystko w tych folderach, w tym nowe pliki.

Zatwierdzenia są przechowywane w **Ustawienia → Zaufane źródła**, a nie w pliku
projektu. Przeniesienie pliku poza zaufaną ścieżkę ponownie wywoła monit.

Zaufanie obejmuje wszystko, co dany plik importuje lub uruchamia — nie jest to
piaskownica. Zatwierdzaj wyłącznie pliki, które kontrolujesz lub których autorom
ufasz.

[Sceny Ebi](../ebi/quickstart.md) (`.ebi`) działają wewnątrz ograniczonego
kompilatora Ebi i nie uruchamiają dowolnych programów zewnętrznych.
