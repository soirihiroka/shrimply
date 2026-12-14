# Ebi Presenter

Öffne ein begrenztes 2D-Foliendeck direkt mit `ebi-presenter deck.ebi`.

* Die Wiedergabe startet beim Öffnen und pausiert am ersten `page()`-Halt.
* <kbd>Rechts</kbd>, <kbd>Bild ab</kbd> oder <kbd>Leertaste</kbd> springt zum nächsten Halt.
* <kbd>Links</kbd> oder <kbd>Bild auf</kbd> springt zurück zum vorherigen Halt (oder kehrt während eines Übergangs zum zuletzt erreichten Halt zurück).
* <kbd>F11</kbd> schaltet den Vollbildmodus um; <kbd>Escape</kbd> verlässt den Vollbildmodus.

Platziere `page()` in der äußeren Animationssequenz überall dort, wo die Wiedergabe pausieren soll. Der Presenter hält außerdem am Ende jeder Animation nach dem letzten `page()` an. Beim regulären Rendern in Ebi wird `page()` mit einer Dauer von null behandelt. Verwende `wait(duration)` für zeitgesteuerte Pausen. Ebenen bleiben über Seiten hinweg bestehen; blende frühere Elemente beim Weiterschalten also aus oder animiere sie hinaus.

```ebi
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

## Release-Archive

Tags, die mit `ebi-presenter-v` beginnen, veröffentlichen Release-Archive auf GitHub Releases:

* **Linux (x86_64)** zielt auf Ubuntu 26.04 mit Vulkan und entweder Wayland oder X11 ab.
* **macOS (Apple Silicon)**: enthält native Bibliotheken unter `lib/`; belasse dieses Verzeichnis neben der ausführbaren Datei.
