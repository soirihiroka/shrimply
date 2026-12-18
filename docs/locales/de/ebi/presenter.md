# Ebi Presenter

Wähle in der Ebi-Webvorschau **Present** für eine Präsentation mit endlicher Dauer. **Fullscreen** öffnet das Vollbild und **Done** führt zur Zeitleiste zurück.

* Die Wiedergabe startet beim Öffnen und pausiert am ersten `page()`-Halt.
* <kbd>Rechts</kbd>, <kbd>Bild ab</kbd> oder <kbd>Leertaste</kbd> springt zum nächsten Halt.
* <kbd>Links</kbd> oder <kbd>Bild auf</kbd> springt zurück zum vorherigen Halt (oder kehrt während eines Übergangs zum zuletzt erreichten Halt zurück).
* <kbd>F11</kbd> schaltet den Vollbildmodus um; <kbd>Escape</kbd> verlässt den Vollbildmodus.

Platziere `page()` in der äußeren Animationssequenz überall dort, wo die Wiedergabe pausieren soll. Der Presenter hält außerdem am Ende jeder Animation nach dem letzten `page()` an. Beim regulären Rendern in Ebi wird `page()` mit einer Dauer von null behandelt. Verwende `wait(duration)` für zeitgesteuerte Pausen. Ebenen bleiben über Seiten hinweg bestehen; blende frühere Elemente beim Weiterschalten also aus oder animiere sie hinaus.

```ebi-demo-open
let first = <Text font_size={64pt}>First page</Text>
first
page()
first.shift([-120%, 0%], duration=0s)
let second = <Text font_size={64pt}>Second page</Text>
second
page()
second.shift([-120%, 0%], duration=300ms)
let third = <Text font_size={64pt}>Third page</Text>
third
page()
```
