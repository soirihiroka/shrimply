# Lippensynchronisation

`mouth()` passt den Mund einer Figur an die Sprache an und verwendet dabei die Formen von [Rhubarb Lip Sync](https://github.com/DanielSWolf/rhubarb-lip-sync#mouth-shapes).

## Mundformen in Ausdrücken verwenden

`mouth()` verwendet den Master-Mix zur aktuellen Zeit. `mouth([1])` verwendet Audiospur 1. `mouth([0, 2])` verwendet diese Spuren.

Das Ergebnis ist eine der folgenden Formen:

| Form | Beispiel | Verwendung |
| --- | --- | --- |
| `A` | <img src="../img/rhubarb/lisa-A.svg" alt="Rhubarb-Mundform A mit geschlossenen Lippen" width="140"> | Geschlossener Mund für M-, B- und P-Laute. |
| `B` | <img src="../img/rhubarb/lisa-B.svg" alt="Rhubarb-Mundform B mit zusammengebissenen Zähnen" width="140"> | Leicht geöffneter Mund mit zusammengebissenen Zähnen, verwendet für die meisten Konsonanten und Laute wie „ee“. |
| `C` | <img src="../img/rhubarb/lisa-C.svg" alt="Rhubarb-Mundform C, mäßig geöffnet" width="140"> | Geöffneter Mund für Vokale wie „eh“ und „ae“. |
| `D` | <img src="../img/rhubarb/lisa-D.svg" alt="Rhubarb-Mundform D, weit geöffnet" width="140"> | Weit geöffneter Mund für Vokale wie „aa“. |
| `E` | <img src="../img/rhubarb/lisa-E.svg" alt="Rhubarb-Mundform E, leicht gerundet" width="140"> | Leicht gerundeter Mund für Laute wie „off“ und „bird“. |
| `F` | <img src="../img/rhubarb/lisa-F.svg" alt="Rhubarb-Mundform F mit gespitzten Lippen" width="140"> | Gespitzte Lippen für Laute wie „you“, „show“ und „way“. |
| `G` | <img src="../img/rhubarb/lisa-G.svg" alt="Rhubarb-Mundform G, bei der die oberen Zähne die Unterlippe berühren" width="140"> | Obere Zähne berühren die Unterlippe für F- und V-Laute. |
| `H` | <img src="../img/rhubarb/lisa-H.svg" alt="Rhubarb-Mundform H mit der Zunge hinter den oberen Zähnen" width="140"> | Angehobene Zunge hinter den oberen Zähnen für lange L-Laute. |
| `X` | <img src="../img/rhubarb/lisa-X.svg" alt="Rhubarb-Mundform X mit entspannt geschlossenen Lippen" width="140"> | Entspannte Ruheposition für Sprechpausen. |

`A` bis `F` sind die Grundformen. `G`, `H` und `X` sind erweiterte Formen, die die Animation verbessern können, sofern die Grafik der Figur sie unterstützt.

Verwende `match`, um die Mundform einem Eigenschaftswert zuzuordnen. Der Fall `_` deckt die übrigen Formen ab.

```ebi
match mouth() {
    case "A" { return 0 }
    case "B" { return 1 }
    case _ { return 2 }
}
```

Während eine Vorschau noch analysiert wird, meldet `mouth()`, dass sie geladen wird. Der Export wartet, bis die Analyse abgeschlossen ist.

Illustrationen der Mundformen von Daniel Wolf.
