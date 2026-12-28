# Manim

Shrimply kann eine [3b1b-Manim](https://github.com/3b1b/manim)-Szene auf der Zeitleiste platzieren. Die Szene wird in der Projekt-Leinwandgröße und Bildrate mit transparentem Hintergrund gerendert.

Manim-Dateien müssen vor der Ausführung freigegeben werden. Siehe [Quellenvertrauen](../integrations.md#source-trust).

Manim-Szenen funktionieren nur in lokalen Desktop-Projekten und sind nicht mit geteilten [Project Server](../../servers/project-server.md)-Projekten oder dem [Web-Editor](../web.md) kompatibel. Da Manim Python direkt gegen lokale Dateien ausführt und benachbarte Module oder externe Assets importieren kann, rendere Manim-Szenen als Mediendateien, bevor du sie einem geteilten Projekt hinzufügst.

## Szene erstellen

Shrimply verwendet eine fest vorgegebene Version von ManimGL. Unter Windows und mit Flatpak lädt Shrimply beim ersten Öffnen einer Manim-Szene die Manim-Umgebung herunter und speichert sie für die Offline-Nutzung zwischen. Windows verwendet `uv` aus der Umgebungsvariable `UV` oder deinem `PATH`, falls verfügbar. Andernfalls lädt Shrimply `uv.exe` herunter, überprüft die Datei und speichert sie unter `%LOCALAPPDATA%\Shrimply\uv`.

Szenendateien importieren `manimlib` und definieren mindestens eine Unterklasse von `Scene`.

```python
from manimlib import *


class HelloShrimply(Scene):
    def construct(self):
        square = Square()
        circle = Circle()
        circle.set_fill(BLUE, opacity=0.5)

        self.play(ShowCreation(square))
        self.wait()
        self.play(ReplacementTransform(square, circle))
        self.wait()
```

Die `play`- und `wait`-Aufrufe der Szene bestimmen ihre Dauer. Shrimply aktualisiert das Element auf der Zeitleiste nach dem Laden der Szene auf diese Dauer. Eine Szene ohne `play`- oder `wait`-Aufruf wird zu einem einzelnen Standbild.

## Szene importieren und bearbeiten

Importiere die `.py`-Datei über **Medien importieren…** auf eine Videospur oder ziehe sie auf die Zeitleiste. Wähle das Element aus, um die Manim-Steuerelemente im Inspektor zu öffnen.

Wenn die Datei mehrere Szenenklassen definiert, wähle eine über das Steuerelement **Szene** aus. Beim Wechseln der Szene werden Parameterwerte der zuvor ausgewählten Szene gelöscht. **Kantenglättung** glättet Kanten, benötigt jedoch mehr Rechenzeit.

Klicke nach dem Bearbeiten des Python-Quelltexts im Manim-Inspektor auf die Schaltfläche zum Neuladen, um die Szene neu zu erstellen und die Szenenliste sowie die Parameter zu aktualisieren. Python-Fehler erscheinen im selben Inspektor.

## Parameter im Inspektor bereitstellen

`shrimply_manim` wandelt Python-Werte in Steuerelemente für den Inspektor um. Jeder Aufruf gibt den in Shrimply festgelegten Wert zurück oder den Standardwert, falls noch kein Wert festgelegt wurde. Shrimply stellt `shrimply_manim` beim Laden der Szene bereit. Es ist nicht Teil von Upstream-Manim.

Rufe die Funktionen innerhalb von `construct` auf, damit jede Szene nur ihre eigenen Steuerelemente anzeigt:

```python
from fractions import Fraction

from manimlib import *
from shrimply_manim import use_color, use_fraction, use_float, use_option


class ReflectedScene(Scene):
    def construct(self):
        radius = use_float(
            1.0,
            min=0.25,
            max=3.0,
            step=0.25,
            key="radius",
            label="Radius",
        )
        color = use_color("blue3", key="color", label="Color")
        entrance = use_option(
            ["Draw", "Fade"],
            key="entrance",
            label="Entrance",
        )
        hold = use_fraction(
            Fraction(1, 2),
            key="hold",
            label="Hold time",
        )

        circle = Circle(radius=radius)
        circle.set_fill(color, opacity=0.5)
        if entrance == "Draw":
            self.play(ShowCreation(circle))
        else:
            self.play(FadeIn(circle))
        self.wait(hold)
```

### Verfügbare Steuerelemente

| Funktion | Steuerelement im Inspektor | Nützliche Optionen |
| --- | --- | --- |
| `use_int(default=0)` | Ganzzahlfeld | `min`, `max` und positives `step` |
| `use_float(default=0.0)` | Dezimalfeld | `min`, `max` und positives `step` |
| `use_fraction(default=Fraction(0))` | Exaktes Dezimalfeld | Für Dauern und andere Werte, die exakt bleiben sollen |
| `use_color(default="blue3")` | Farbauswahl | Ein `#RRGGBB`-Wert oder eine Adwaita-Farbe von `blue1` bis `blue5` sowie entsprechend für green, yellow, orange, red, purple, brown, light und dark |
| `use_option(options, default=None)` | Auswahlmenü | Eine nicht-leere Sequenz eindeutiger Zeichenketten; die erste ist der Standard, wenn `default` weggelassen wird |
| `use_bool(default=False)` | Schalter | `True` oder `False` |
| `use_string(default="")` | Einzeiliges Textfeld | Beliebige Zeichenkette |

Jede Funktion akzeptiert außerdem die reinen Schlüsselwortargumente `key` und `label`. `label` ist der im Inspektor angezeigte Name. `key` ist die stabile Kennung, unter der der Wert im Projekt gespeichert wird.

### Parameterrichtlinien

* Gib jedem Parameter einen expliziten, eindeutigen `key`. Ein automatisch erzeugter Schlüssel folgt der Aufrufreihenfolge, sodass das Hinzufügen oder Verschieben eines Parameters einen gespeicherten Wert dem falschen Steuerelement zuordnen kann.
* Halte die Aufrufe unbedingt und in einer stabilen Reihenfolge, damit sich der Inspektor nicht verändert, wenn ein anderer Parameter geändert wird.
* Betrachte den Typ eines Schlüssels als unveränderlich. Wenn sich der Typ ändert, wähle einen neuen Schlüssel oder setze den Parameter im Inspektor zurück.
* Ein Parameter auf Modulebene, einschließlich eines Parameters in einem Geschwistermodul, das die Szene importiert, erscheint in jeder Szene der Datei. Szenenspezifische Werte gehören in `construct`.
