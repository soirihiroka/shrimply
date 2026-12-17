# GitHub Copilot

Shrimply kann beim Bearbeiten von [Eigenschaftsausdrücken](../../ebi/expressions.md) und `.ebi`-Dateien im Tab **Quelle** des Clip-Inspektors Inline-Vorschläge von GitHub Copilot anzeigen. Wähle **Vorschau**, um die Animation anzusehen, und **Quelle**, um zum Code zurückzukehren.

## Einrichtung

1. Öffne **Einstellungen → Integrationen → GitHub Copilot**.
2. Wenn dir **Installieren** angezeigt wird, wähle diese Option aus, um den eigenständigen [GitHub Copilot Language Server](https://github.com/github/copilot-language-server-release#readme) über npm herunterzuladen. Shrimply überprüft den Download und installiert ihn für dein Benutzerkonto. Du kannst diesen Schritt überspringen, wenn Shrimply `copilot-language-server` bereits in deinem `PATH` findet.
3. Wähle **Anmelden** und gib den in Shrimply angezeigten Gerätecode auf der sich öffnenden GitHub-Seite ein.

Das Installationsprogramm unterstützt Linux, macOS und Windows auf x64 und ARM64. Es funktioniert ohne installiertes Node.js, npm oder Bun.

Shrimply stellt eine gespeicherte Anmeldung bei späteren Starts automatisch wieder her.

## Inline-Vorschläge

Verwende den Schalter **Inline-Vorschläge** unter **GitHub Copilot**, um Vorschläge ein- oder auszuschalten, während du angemeldet bleibst. Wenn die Option aktiviert ist, teilt Shrimply den aktiven Ausdruck und relevanten Ebi-Referenztext bzw. den Quelltext der aktiven Ebi-Datei mit GitHub Copilot.

Vorschläge erscheinen am Ende einer Zeile:

- <kbd>Tab</kbd>: Vorschlag übernehmen
- <kbd>Esc</kbd>: Vorschlag verwerfen
- <kbd>Strg+Umschalt+Leertaste</kbd>: Vorschlag manuell anfordern
