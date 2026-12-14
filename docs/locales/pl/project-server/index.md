# Jak to działa

`shrimply-project-server` obsługuje współdzielone projekty Shrimply, historię wersji, media adresowane zawartością oraz sesje przechwytywania na żywo przez gRPC po HTTP/2 (protokół 6, domyślny port `27486`).

- **`GET /v1`** zwraca wersję protokołu, wersję kompilacji, rewizję Git oraz nazwę serwera w celu sprawdzenia zgodności przed logowaniem.
- **Wykrywanie w sieci LAN** rozgłasza usługę `_shrimply._tcp.local.` przez DNS-SD na adresach innych niż loopback, chyba że ustawiono `SHRIMPLY_PROJECT_SERVER_DISCOVERY=0`.
- **Pamięć masowa** przechowuje metadane, rewizje oraz osadzone pliki tekstowe w jednej bazie danych SQLite, a zdeduplikowane media binarne w `<database>.blobs/<sha256>` (wznawialne przesyłanie w częściach, odczyt zakresów bajtów, współdzielone szczyty przebiegów falowych). Opcja **Wyczyść pamięć podręczną** usuwa lokalnie pobrane media i zasoby Ebi.

## Projekty współdzielone

Wybierz swój [serwer projektów](install.md) w sekcji **Lokalizacja** podczas tworzenia projektu lub otwórz istniejący projekt współdzielony z poziomu programu uruchamiającego. Współpracownicy zachowują niezależne głowice odtwarzania i zaznaczenia; nienakładające się zmiany są scalane z najnowszą rewizją, natomiast aktywne edycje wymagają połączenia z serwerem.

Użyj polecenia **Zapisz jako**, aby wyeksportować lokalny plik `.shrimp` wraz z sąsiadującym folderem `.media` (przenoś je zawsze razem). Wyrenderuj źródła z programów Blender i Manim do plików multimedialnych przed zaimportowaniem ich do projektu współdzielonego. Serwer przekazuje również na żądanie współdzielone strumienie przechwytywania na żywo oraz zdalne nagrania pomiędzy połączonymi hostami.

## Historia wersji

Każda opublikowana zmiana tworzy nową rewizję. Aktualizuj Shrimply i serwer projektów równocześnie. Odwołuj się do projektu współdzielonego w CLI za pomocą `SERVER_URL#PROJECT_UUID`:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Usuń flagę `--dry-run`, aby opublikować przywróconą rewizję jako nową wersję główną (`--expected-head` odrzuci przywracanie, jeśli w międzyczasie pojawiły się nowsze zmiany).

## Pliki tekstowe projektu

Projekty mogą osadzać skrypty i dane tekstowe pod ścieżkami rozróżniającymi wielkość liter (do 512 plików, po 256 KiB każdy, łącznie 2 MiB). Kontrola sum kontrolnych zapobiega nadpisywaniu równoległych zmian przez nieaktualne zapisy:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Osadzone skrypty Ebi rozwiązują względne importy wewnątrz drzewa plików projektu; zdalne zasoby HTTP pobierane przez współdzielony skrypt Ebi są przypinane na serwerze dla wszystkich współpracowników.
