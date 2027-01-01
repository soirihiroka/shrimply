# Presenter

Die Ebi-Webvorschau öffnet Animationen mit endlicher Dauer und `page()`-Stopps automatisch als Präsentationen. Mit den Pfeilen wechselst du die Seite und mit dem Symbol mit vier Ecken schaltest du den Vollbildmodus ein oder aus.

* Die Wiedergabe startet beim Öffnen und pausiert am ersten `page()`-Halt.
* <kbd>Rechts</kbd>, <kbd>Bild ab</kbd> oder <kbd>Leertaste</kbd> springt zum nächsten Halt.
* <kbd>Links</kbd> oder <kbd>Bild auf</kbd> springt zurück zum vorherigen Halt (oder kehrt während eines Übergangs zum zuletzt erreichten Halt zurück).
* <kbd>F11</kbd> schaltet den Vollbildmodus um; <kbd>Escape</kbd> verlässt den Vollbildmodus.

Platziere `page()` in der äußeren Animationssequenz überall dort, wo die Wiedergabe pausieren soll. Der Presenter hält außerdem am Ende jeder Animation nach dem letzten `page()` an. Beim regulären Rendern in Ebi wird `page()` mit einer Dauer von null behandelt. Verwende `wait(duration)` für zeitgesteuerte Pausen. Ebenen bleiben über Seiten hinweg bestehen; blende frühere Elemente beim Weiterschalten also aus oder animiere sie hinaus.

```ebi-scene
scenes/presenter.ebi
```

Rendere über die CLI eine einzelne Folie mit `ebi render deck.ebi --page 1 --output slide.png` oder exportiere alle Seiten in einem Durchgang mit `ebi pages deck.ebi --output slides/`.
