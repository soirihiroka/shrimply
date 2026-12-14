# Instalacja serwera projektów

## Uruchamianie z użyciem Docker

Utwórz plik `project-server.env` z danymi logowania (to konto ma dostęp do wszystkich projektów na serwerze):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Zapisz plik `compose.yaml` obok `project-server.env` i uruchom go poleceniem `docker compose up -d`:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:dev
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

Taka konfiguracja wiąże serwer z adresem `127.0.0.1:27486` do użytku lokalnego lub za odwrotnym proxy. Aby uzyskać bezpośredni dostęp w sieci LAN z wykrywaniem DNS-SD, zastąp `ports` opcją `network_mode: host` i ustaw `SHRIMPLY_PROJECT_SERVER_NAME`, aby Docker nie raportował identyfikatora kontenera.

## Przechowywanie danych

Serwer przechowuje plik `/data/projects.sqlite` (metadane i osadzony tekst) obok katalogu `/data/projects.sqlite.blobs/` (media adresowane zawartością; nazwa powstaje przez dodanie `.blobs` do ścieżki bazy danych).

Aby zamontować katalogi hosta (bind-mount) zamiast woluminu nazwanego, nadaj im uprawnienia zapisu dla UID/GID `10001` kontenera (np. `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) i zamontuj je w `/data` (oraz opcjonalnie drugi dysk w `/data/projects.sqlite.blobs`). Zatrzymaj serwer przed tworzeniem kopii zapasowej lub przenoszeniem obu ścieżek razem.

## Konfiguracja

### Zmienne środowiskowe

| Zmienna | Wymagana | Wartość domyślna | Opis |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Tak | — | Nazwa użytkownika do logowania (niepusta, bez znaku `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Tak | — | Hasło do logowania (niepuste). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | Nie | Nazwa hosta | Wyświetlana nazwa dla `GET /v1`, katalogu i wykrywania w sieci LAN (maks. 80 znaków). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | Nie | Włączone (poza loopback) | Ustaw `0`, aby wyłączyć rozgłaszanie DNS-SD w sieci LAN (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | Nie | Wyłączone | Ścieżka gniazda Uniksa z `packaging/project-server-maintenance.py` do zdalnego restartu/aktualizacji. |
| `SHRIMPLY_BUILD_GIT_HASH` | Nie | — | 40-znakowy skrót SHA commita zgłaszany przez `GET /v1` i `--build-info` (wymagany do zdalnej obsługi technicznej). |

### Argumenty CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

- `LISTEN_ADDRESS` domyślnie przyjmuje wartość `0.0.0.0:27486`.
- `DATABASE_PATH` w Dockerze domyślnie wskazuje `/data/projects.sqlite`.
- `--version` i `--build-info` wyświetlają metadane wersji/protokołu i kończą działanie.

## Łączenie z poziomu Shrimply

1. Dodaj adres URL serwera (np. `http://127.0.0.1:27486`) w **Ustawienia → Serwery → Serwery projektów** i zaloguj się (lub użyj `shrimply project login`). Same nazwy hostów próbują najpierw połączenia HTTPS, a następnie HTTP na porcie `27486`.
2. [Utwórz lub otwórz projekt współdzielony](index.md#shared-projects) z poziomu programu uruchamiającego.

Za odwrotnym proxy zakończ szyfrowanie HTTPS i przekieruj żądania `GET /v1`, `/shrimply.project.v4.ProjectSignIn/*` oraz `/shrimply.project.v4.ProjectService/*` przez nieszyfrowany protokół HTTP/2 (usuwając ewentualny prefiks ścieżki URL).

## Zdalny restart i aktualizacja

Na hoście Linux z Docker Compose uruchom menedżera obsługi technicznej:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Zamontuj `./project-server-maintenance:/maintenance` w kontenerze (nie sam plik gniazda), ustaw `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` i przekieruj `/shrimply.project.maintenance.v1.ProjectMaintenance/*`, jeśli używasz odwrotnego proxy.

| Opcja | Wartość domyślna | Opis |
| --- | --- | --- |
| `--compose-file` | Wymagana | Ścieżka do pliku `compose.yaml`. |
| `--socket` | Wymagana | Ścieżka na hoście dla gniazda Uniksa. |
| `--service` | `shrimply-project-server` | Nazwa usługi Compose. |
| `--server-uid` | `10001` | UID na hoście uprawniony do łączenia się z gniazdem. |
| `--pull` | Wyłączone | Odpytuje rejestr co 5 min w poszukiwaniu aktualizacji (w przeciwnym razie sprawdza lokalny obraz co 15 s pod kątem restartów). |
