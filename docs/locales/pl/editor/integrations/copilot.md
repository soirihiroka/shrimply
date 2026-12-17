# GitHub Copilot

Shrimply może wyświetlać sugestie w linii usługi GitHub Copilot podczas edycji [wyrażeń właściwości](../../ebi/expressions.md) i plików `.ebi` na karcie **Źródło** w inspektorze klipu. Wybierz **Podgląd**, aby zobaczyć animację, i **Źródło**, aby wrócić do kodu.

## Konfiguracja

1. Otwórz **Ustawienia → Integracje → GitHub Copilot**.
2. Jeśli widzisz przycisk **Zainstaluj**, wybierz go, aby pobrać samodzielny
   [serwer językowy GitHub Copilot](https://github.com/github/copilot-language-server-release#readme)
   z npm. Shrimply zweryfikuje pobrany plik i zainstaluje go dla Twojego konta
   użytkownika. Możesz pominąć ten krok, jeśli Shrimply już znajduje
   `copilot-language-server` w zmiennej `PATH`.
3. Wybierz **Zaloguj się** i wpisz kod urządzenia wyświetlony w Shrimply na
   stronie GitHub, która się otworzy.

Instalator obsługuje systemy Linux, macOS i Windows na architekturach x64 oraz ARM64.
Działa bez zainstalowanego Node.js, npm ani Bun.

Shrimply automatycznie przywraca zapisane logowanie przy kolejnych uruchomieniach.

## Sugestie w linii

Użyj przełącznika **Sugestie w linii** w sekcji **GitHub Copilot**, aby włączać
lub wyłączać podpowiedzi bez wylogowywania się. Gdy funkcja jest włączona, Shrimply
udostępnia usłudze GitHub Copilot aktywne wyrażenie wraz z odpowiednim tekstem
dokumentacji Ebi albo kod źródłowy aktywnego pliku Ebi.

Sugestie pojawiają się na końcu wiersza:

- <kbd>Tab</kbd>: zaakceptuj sugestię
- <kbd>Esc</kbd>: odrzuć sugestię
- <kbd>Ctrl+Shift+Space</kbd>: poproś o sugestię ręcznie
