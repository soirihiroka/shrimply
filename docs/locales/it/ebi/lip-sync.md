# Sincronizzazione labiale

`mouth()` adatta la bocca di un personaggio al parlato, usando le forme di
[Rhubarb Lip Sync](https://github.com/DanielSWolf/rhubarb-lip-sync#mouth-shapes).

## Uso delle forme della bocca nelle espressioni

`mouth()` usa il mix principale al tempo corrente. `mouth([1])` usa la traccia
audio 1. `mouth([0, 2])` usa quelle tracce.

Il risultato è una di queste forme:

| Forma | Esempio | Uso |
| --- | --- | --- |
| `A` | <img src="../img/rhubarb/lisa-A.svg" alt="Forma della bocca Rhubarb A, con labbra chiuse" width="140"> | Bocca chiusa per i suoni M, B e P. |
| `B` | <img src="../img/rhubarb/lisa-B.svg" alt="Forma della bocca Rhubarb B, con denti stretti" width="140"> | Bocca leggermente aperta con denti stretti, usata per la maggior parte delle consonanti e suoni come “ee”. |
| `C` | <img src="../img/rhubarb/lisa-C.svg" alt="Forma della bocca Rhubarb C, moderatamente aperta" width="140"> | Bocca aperta per vocali come “eh” e “ae”. |
| `D` | <img src="../img/rhubarb/lisa-D.svg" alt="Forma della bocca Rhubarb D, ben aperta" width="140"> | Bocca ben aperta per vocali come “aa”. |
| `E` | <img src="../img/rhubarb/lisa-E.svg" alt="Forma della bocca Rhubarb E, leggermente arrotondata" width="140"> | Bocca leggermente arrotondata per suoni come “off” e “bird”. |
| `F` | <img src="../img/rhubarb/lisa-F.svg" alt="Forma della bocca Rhubarb F, con labbra protese" width="140"> | Labbra protese per suoni come “you”, “show” e “way”. |
| `G` | <img src="../img/rhubarb/lisa-G.svg" alt="Forma della bocca Rhubarb G, con i denti superiori che toccano il labbro inferiore" width="140"> | Denti superiori a contatto con il labbro inferiore per i suoni F e V. |
| `H` | <img src="../img/rhubarb/lisa-H.svg" alt="Forma della bocca Rhubarb H, con la lingua dietro i denti superiori" width="140"> | Lingua sollevata dietro i denti superiori per i suoni L lunghi. |
| `X` | <img src="../img/rhubarb/lisa-X.svg" alt="Forma della bocca Rhubarb X, con labbra chiuse e rilassate" width="140"> | Posizione rilassata a riposo usata per le pause nel parlato. |

Le forme da `A` a `F` sono quelle di base. `G`, `H` e `X` sono forme estese
che possono migliorare l'animazione quando la grafica del personaggio le supporta.

Usa `match` per mappare la forma della bocca al valore di una proprietà. Il caso `_`
copre le forme rimanenti.

```ebi
match mouth() {
    case "A" { return 0 }
    case "B" { return 1 }
    case _ { return 2 }
}
```

Mentre un'anteprima è ancora in fase di analisi, `mouth()` segnala che è in caricamento.
L'esportazione attende il completamento dell'analisi.

Illustrazioni delle forme della bocca di Daniel Wolf.
