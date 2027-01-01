# Serwer projektów

Hostuj współdzielone projekty Shrimply, historię rewizji, synchronizowane
multimedia oraz sesje przechwytywania na żywo na lokalnej lub zdalnej maszynie
(domyślny port `27486`).

## Uruchamianie za pomocą Docker Compose

Utwórz plik `project-server.env` z danymi logowania (to konto ma dostęp do
wszystkich projektów na serwerze):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Zapisz `compose.yaml` obok `project-server.env` i uruchom kontener poleceniem
`docker compose up -d`:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:tumbleweed
    restart: unless-stopped
    env_file:
      - project-server.env
    ports:
      - "127.0.0.1:27486:27486"
    volumes:
      - shrimply-projects:/data

volumes:
  shrimply-projects:
```

Taka konfiguracja wiąże serwer z `127.0.0.1:27486` na potrzeby dostępu
lokalnego lub przez reverse proxy. Aby uzyskać bezpośredni dostęp w sieci LAN z
automatycznym wykrywaniem DNS-SD, zastąp `ports` opcją `network_mode: host` i
ustaw `SHRIMPLY_PROJECT_SERVER_NAME`, aby Docker nie rozgłaszał identyfikatora
kontenera.

## Łączenie z Shrimply

1. Otwórz **Ustawienia → Serwery → Serwery projektów**, dodaj adres URL serwera
   (np. `http://127.0.0.1:27486`) i zaloguj się, albo uruchom
   `shrimply project login` z [CLI](../editor/cli.md). Same nazwy hostów
   najpierw próbują HTTPS, a następnie HTTP na porcie `27486`.
2. Wybierz serwer w polu **Lokalizacja** podczas tworzenia nowego projektu lub
   otwórz istniejący projekt współdzielony z ekranu startowego.

Za reverse proxy zakończ szyfrowanie HTTPS i przekazuj `GET /v1`,
`/shrimply.project.v4.ProjectSignIn/*` oraz
`/shrimply.project.v4.ProjectService/*` po nieszyfrowanym HTTP/2, usuwając
ewentualny prefiks ścieżki URL.

## Projekty współdzielone i historia wersji

Lokalne bazy danych i projekty współdzielone używają tego samego grafu historii. Otwórz **Ustawienia projektu → Historia** w edytorze lub **Właściwości → Historia** w ekranie startowym. Graf pokazuje wszystkie gałęzie, zaczynając od najnowszej rewizji. Każda kropka to rewizja. Podążaj w dół kolorową linią, aby zobaczyć, gdzie zaczęła się gałąź. **HEAD** oznacza otwartą gałąź, a gwiazdka oznacza gałąź domyślną.

Wybierz rewizję, aby zobaczyć pod grafem jej opis oraz zmiany względem rewizji nadrzędnej. Każda edytowana właściwość pokazuje razem starą i nową wartość, na przykład **Szerokość płótna** 1920 → 1080. Wybierz gałąź lub punkt kontrolny na pasku bocznym, aby do niego przejść. Kliknij wiersz prawym przyciskiem myszy lub otwórz menu **⋮**, aby pracować z tą rewizją. **Porównaj od tego miejsca** używa wybranej rewizji jako punktu wyjścia, dopóki nie zakończysz porównywania.

Użyj strzałek, aby rozwinąć lub zwinąć edycje. Punkt rozwidlenia pozostaje widoczny nawet wtedy, gdy jego grupa jest zwinięta. Graf pokazuje odziedziczone edycje raz, na gałęzi, na której zostały wprowadzone.

- **Podgląd** otwiera kopię tylko do odczytu w osobnym oknie aplikacji desktopowej.
- **Przełącz na wersję** otwiera edytowalną kopię dowolnej rewizji. Pierwsza zapisana zmiana tworzy gałąź w tej rewizji. Zamknięcie bez edycji nie tworzy nowej gałęzi.
- Wybierz rewizję, aby otworzyć jej gałąź, zmienić jej nazwę lub wybrać **Ustaw jako domyślny**. Zmiana domyślnej gałęzi wpływa na przyszłe otwarcia. Edytorzy już pracujący na danej gałęzi na niej pozostają.
- **Utwórz punkt kontrolny…** nadaje rewizji tytuł i opcjonalny opis. Punkt kontrolny grupuje wszystkie edycje od poprzedniego punktu kontrolnego, w tym pracę współpracowników. Późniejsze edycje tworzą grupę na końcu gałęzi. Rozwiń dowolną grupę, aby porównać, przełączyć się na rewizję lub utworzyć punkt kontrolny na pojedynczej edycji. Stan rozwinięcia jest lokalny dla Twojego widoku.
- Punkt kontrolny pojawia się na każdej gałęzi, która zawiera jego rewizję. Na przykład dodanie punktu kontrolnego w rewizji 20 między punktami kontrolnymi w rewizjach 10 i 30 dzieli grupę na 11–20 oraz 21–30 w historii liniowej. Jego usunięcie ponownie łączy grupy. Każda rewizja pozostaje dostępna.

Współpracownicy na jednej gałęzi zachowują niezależne głowice odtwarzania i zaznaczenia. Shrimply automatycznie stosuje zgodne edycje do najnowszej rewizji. Jeśli jednoczesne edycje są w konflikcie, opcja **Zapisz jako nową gałąź** zachowuje Twój szkic na osobnej gałęzi i otwiera ją. **Przeładuj gałąź** prosi o potwierdzenie przed zastąpieniem Twojego szkicu wersją współdzieloną. Aktywna edycja wymaga połączenia z serwerem. Każda rewizja ma co najwyżej jednego rodzica. Nie ma scalania między gałęziami.

- **Zapisz jako…** zapisuje bieżącą współdzieloną rewizję jako nowy lokalny projekt `.shrimplydb` lub migawkę `.shrimp`. Historia serwera pozostaje na serwerze. Zachowaj sąsiadujący folder `.media` razem z zapisanym plikiem.
- Sceny [Blender](../editor/integrations/blender.md) i [Manim](../editor/integrations/manim.md) są obsługiwane wyłącznie w lokalnych projektach desktopowych — uruchamiają zewnętrzne narzędzia lokalne i polegają na lokalnych importach lub zewnętrznych zasobach, które nie są dołączane na serwerze. Wyrenderuj je do plików multimedialnych przed dodaniem do projektu współdzielonego.
- **Ustawienia → Cache → Wyczyść** usuwa lokalnie pobrane media i przypięte zdalne zasoby Ebi bez wpływu na pamięć serwera.

### Historia wersji w CLI

Aktualizuj Shrimply i serwer projektów jednocześnie. Odwołuj się do projektu współdzielonego w CLI za pomocą `SERVER_URL#PROJECT_UUID`, aby podążać za jego bieżącą domyślną gałęzią.

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history branches
shrimply --project "$shared_project" project history list --grouped
shrimply --project "$shared_project" project history checkout --revision 8
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history checkpoint --revision 12 --name 'Review cut' --description 'Trimmed the opening scene'
shrimply --project "$shared_project" --dry-run project history remove-checkpoint --revision 12
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Użyj zwróconej wartości `target` z `checkout` lub `branches` jako kolejnego argumentu `--project`, aby pozostać na tej gałęzi. Polecenie `checkout` za każdym razem tworzy nowy cel. Używaj ponownie tego samego celu, aby kontynuować jego edycję. Użyj `project history rename-branch --branch UUID --name NAME` oraz `project history make-default --branch UUID` z identyfikatorem gałęzi z `branches`. Pomiń `--grouped`, aby wyświetlić każdą edycję.

Pomiń `--dry-run` przy `restore`, aby opublikować przywróconą rewizję jako nowy koniec gałęzi (`--expected-head` przerywa operację, jeśli w międzyczasie pojawiły się nowsze edycje).

### Osadzone pliki tekstowe projektu

Projekty mogą osadzać skrypty i dane tekstowe w ścieżkach rozróżniających
wielkość liter:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Osadzone skrypty Ebi rozwiązują importy względne wewnątrz drzewa plików
projektu, a zdalne zasoby HTTP pobierane przez współdzielony skrypt Ebi są
przypinane na serwerze dla wszystkich współpracowników.

## Przechowywanie danych, konfiguracja i aktualizacje

Kontener przechowuje `/data/projects.sqlite` obok `/data/projects.sqlite.blobs/`. Aby zamontować katalogi hosta (bind-mount) zamiast nazwanego woluminu, nadaj im uprawnienia zapisu dla UID/GID `10001` (na przykład `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) i zamontuj je w `/data`. Zatrzymaj serwer przed utworzeniem kopii zapasowej lub przeniesieniem obu ścieżek razem.

Zaktualizuj jednocześnie edytor i serwer dla protokołu projektów w wersji 7. Przed pierwszym uruchomieniem wykonaj kopię zapasową obu ścieżek. Aktualizacja umieszcza istniejące rewizje na gałęzi **Main**, zachowuje ich identyfikatory i zamienia istniejące nazwy wersji w punkty kontrolne. Aby cofnąć aktualizację, przywróć razem bazę danych i pliki blob sprzed aktualizacji.

### Zmienne środowiskowe i CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

`LISTEN_ADDRESS` ma wartość domyślną `0.0.0.0:27486`; `DATABASE_PATH` w Dockerze
ma wartość domyślną `/data/projects.sqlite` (`--version` i `--build-info`
wypisują metadane wersji i kończą działanie).

| Zmienna | Wymagana | Domyślnie | Opis |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Tak | Brak | Nazwa użytkownika do logowania (niepusta, bez `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Tak | Brak | Hasło do logowania (niepuste). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | Nie | Nazwa hosta | Nazwa wyświetlana w katalogu i wykrywaniu LAN (maks. 80 znaków). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | Nie | Włączone (poza loopback) | Ustaw `0`, aby wyłączyć LAN DNS-SD (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | Nie | Wyłączone | Ścieżka gniazda Unix z `packaging/project-server-maintenance.py` do zdalnego restartu/aktualizacji. |
| `SHRIMPLY_BUILD_GIT_HASH` | Nie | Brak | 40-znakowy SHA commita wymagany do weryfikacji zdalnej konserwacji. |

### Zdalny restart i aktualizacja

Na hoście Linux z Docker Compose uruchom menedżera konserwacji obok Compose:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Zamontuj przez bind `./project-server-maintenance:/maintenance` w kontenerze
(zamontuj katalog, nie sam plik gniazda), ustaw
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` i
przekazuj `/shrimply.project.maintenance.v1.ProjectMaintenance/*`, jeśli
korzystasz z reverse proxy.

| Opcja | Domyślnie | Opis |
| --- | --- | --- |
| `--compose-file` | Wymagana | Ścieżka do `compose.yaml`. |
| `--socket` | Wymagana | Ścieżka na hoście dla gniazda Unix. |
| `--service` | `shrimply-project-server` | Nazwa usługi Compose. |
| `--server-uid` | `10001` | UID hosta uprawniony do łączenia się z gniazdem. |
| `--pull` | Wyłączone | Odpytuje rejestr co 5 min o aktualizacje (w przeciwnym razie co 15 s sprawdza lokalny obraz pod kątem restartów). |
