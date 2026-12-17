# GitHub Copilot

Shrimply può mostrare i suggerimenti in linea di GitHub Copilot durante la
modifica di [espressioni delle proprietà](../../ebi/expressions.md) e file
`.ebi` nella scheda **Sorgente** dell'ispettore della clip. Seleziona
**Anteprima** per vedere l'animazione e **Sorgente** per tornare al codice.

## Configurazione

1. Apri **Impostazioni → Integrazioni → GitHub Copilot**.
2. Se visualizzi **Installa**, selezionalo per scaricare il
   [language server standalone di GitHub Copilot](https://github.com/github/copilot-language-server-release#readme)
   da npm. Shrimply verifica il download e lo installa per il tuo account
   utente. Puoi saltare questo passaggio se Shrimply trova già
   `copilot-language-server` nel tuo `PATH`.
3. Seleziona **Accedi** e inserisci il codice dispositivo mostrato in Shrimply
   nella pagina GitHub che si apre.

Il programma di installazione supporta Linux, macOS e Windows su architetture
x64 e ARM64. Funziona senza che Node.js, npm o Bun siano installati.

Shrimply ripristina automaticamente un accesso salvato agli avvii successivi.

## Suggerimenti in linea

Usa l'interruttore **Suggerimenti in linea** sotto **GitHub Copilot** per
attivare o disattivare i suggerimenti rimanendo connesso. Quando è abilitato,
Shrimply condivide con GitHub Copilot l'espressione attiva e il testo di
riferimento Ebi pertinente, oppure il codice sorgente del file Ebi attivo.

I suggerimenti appaiono alla fine di una riga:

- <kbd>Tab</kbd>: accetta il suggerimento
- <kbd>Esc</kbd>: chiudi il suggerimento
- <kbd>Ctrl+Maiusc+Spazio</kbd>: richiedi un suggerimento manualmente
